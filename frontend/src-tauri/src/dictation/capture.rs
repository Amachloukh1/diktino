//! Microphone-only capture for dictation.
//!
//! Independent of the meeting pipeline (no system audio, no recording file):
//! the samples stay in memory and are dropped after transcription. The cpal
//! stream lives on its own thread because `cpal::Stream` is not `Send` on all
//! platforms (same approach as Handy's recorder, MIT). The audio callback only
//! downmixes to mono and pushes into a lock-free ring buffer; the capture
//! thread drains it into the in-memory buffer.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use ringbuf::traits::{Consumer, Producer, Split};
use ringbuf::{HeapProd, HeapRb};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Audio captured for one dictation (mono, f32, device sample rate).
pub struct Captured {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    /// Name of the microphone that was actually opened (for diagnostics and
    /// user-facing hints; never logged together with audio content).
    pub device_name: String,
}

impl Captured {
    /// Peak absolute amplitude (0.0 = digital silence, 1.0 = full scale).
    pub fn peak(&self) -> f32 {
        self.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }
}

/// Below this peak the microphone delivered (practically) no signal at all:
/// muted, disconnected jack, blocked by Windows privacy settings, or the wrong
/// device. Real speech, even quiet, is far above this.
pub const NO_SIGNAL_PEAK: f32 = 0.002;

/// Strip the ` (input)` / ` (output)` suffix some device lists append.
fn base_device_name(name: &str) -> &str {
    name.trim()
        .trim_end_matches(" (input)")
        .trim_end_matches(" (output)")
}

pub struct ActiveCapture {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<Result<Captured, String>>>,
}

impl ActiveCapture {
    /// Stop the stream and return everything recorded so far. Blocking.
    pub fn finish(mut self) -> Result<Captured, String> {
        self.stop.store(true, Ordering::SeqCst);
        match self.join.take() {
            Some(j) => j
                .join()
                .map_err(|_| crate::i18n::tr("Die Mikrofonaufnahme ist unerwartet beendet worden."))?,
            None => Err(crate::i18n::tr("Keine Aufnahme aktiv.")),
        }
    }
}

impl Drop for ActiveCapture {
    fn drop(&mut self) {
        // Never leave the microphone open if a capture is abandoned.
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Look up an input device by name (exact, then the loose `contains` match the
/// meeting pipeline uses on Windows). `None` when no such device exists.
pub(crate) fn find_named_device(name: &str) -> Option<cpal::Device> {
    #[cfg(target_os = "linux")]
    let _guard = crate::audio::devices::platform::linux::ALSA_GLOBAL_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let wanted = base_device_name(name);
    if wanted.is_empty() {
        return None;
    }
    let devices: Vec<cpal::Device> = cpal::default_host().input_devices().ok()?.collect();
    let exact = devices
        .iter()
        .position(|d| d.name().map(|n| n == wanted).unwrap_or(false));
    let idx = exact.or_else(|| {
        devices
            .iter()
            .position(|d| d.name().map(|n| n.contains(wanted)).unwrap_or(false))
    })?;
    devices.into_iter().nth(idx)
}

fn find_device(preferred: Option<&str>) -> Result<cpal::Device, String> {
    if let Some(name) = preferred.filter(|n| !n.trim().is_empty()) {
        if let Some(d) = find_named_device(name) {
            return Ok(d);
        }
        log::info!("dictation: preferred microphone not found via cpal, using default input");
    }

    #[cfg(target_os = "linux")]
    let _guard = crate::audio::devices::platform::linux::ALSA_GLOBAL_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    cpal::default_host()
        .default_input_device()
        .ok_or_else(|| crate::i18n::tr("Es wurde kein Mikrofon gefunden."))
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut producer: HeapProd<f32>,
    overflow: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|s| s.to_sample::<f32>()).sum();
                if producer.try_push(sum / frame.len() as f32).is_err() {
                    overflow.store(true, Ordering::Relaxed);
                }
            }
        },
        |err| log::warn!("dictation: microphone stream error: {}", err),
        None,
    )
}

/// Open the microphone and start recording. Returns once the stream is
/// running (or failed to start). `on_limit` is called from the capture thread
/// when `max_duration` is reached; the capture keeps the audio until
/// [`ActiveCapture::finish`] is called.
pub fn start(
    preferred_device: Option<String>,
    max_duration: Duration,
    on_limit: impl FnOnce() + Send + 'static,
) -> Result<ActiveCapture, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

    let join = std::thread::Builder::new()
        .name("dictation-capture".into())
        .spawn(move || -> Result<Captured, String> {
            let open = || -> Result<(cpal::Stream, ringbuf::HeapCons<f32>, u32, Arc<AtomicBool>, String), String> {
                let device = find_device(preferred_device.as_deref())?;
                let device_name = device.name().unwrap_or_else(|_| crate::i18n::tr("Mikrofon"));
                let supported = device.default_input_config().map_err(|e| {
                    log::warn!("dictation: no input config: {}", e);
                    crate::i18n::tr("Das Mikrofon kann nicht geöffnet werden.")
                })?;
                let sample_rate = supported.sample_rate().0;
                let format = supported.sample_format();
                let config: cpal::StreamConfig = supported.into();
                // Two seconds of headroom between callback and drain loop.
                let rb = HeapRb::<f32>::new((sample_rate as usize * 2).max(32_000));
                let (prod, cons) = rb.split();
                let overflow = Arc::new(AtomicBool::new(false));
                let stream = match format {
                    cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, prod, overflow.clone()),
                    cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, prod, overflow.clone()),
                    cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, prod, overflow.clone()),
                    cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, prod, overflow.clone()),
                    cpal::SampleFormat::F64 => build_stream::<f64>(&device, &config, prod, overflow.clone()),
                    other => {
                        log::warn!("dictation: unsupported sample format {:?}", other);
                        return Err(crate::i18n::tr("Das Mikrofonformat wird nicht unterstützt."));
                    }
                }
                .map_err(|e| {
                    log::warn!("dictation: build_input_stream failed: {}", e);
                    crate::i18n::tr("Das Mikrofon kann nicht geöffnet werden.")
                })?;
                stream.play().map_err(|e| {
                    log::warn!("dictation: stream play failed: {}", e);
                    crate::i18n::tr("Das Mikrofon kann nicht gestartet werden.")
                })?;
                log::info!(
                    "dictation: microphone '{}' opened ({} Hz, {} ch, {:?})",
                    device_name, sample_rate, config.channels, format
                );
                Ok((stream, cons, sample_rate, overflow, device_name))
            };

            let (stream, mut cons, sample_rate, overflow, device_name) = match open() {
                Ok(v) => {
                    let _ = ready_tx.send(Ok(()));
                    v
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e.clone()));
                    return Err(e);
                }
            };

            let started = Instant::now();
            let mut samples: Vec<f32> = Vec::with_capacity(sample_rate as usize * 10);
            let mut scratch = vec![0.0f32; 4096];
            let mut on_limit = Some(on_limit);
            while !stop_thread.load(Ordering::SeqCst) {
                loop {
                    let n = cons.pop_slice(&mut scratch);
                    if n == 0 {
                        break;
                    }
                    if on_limit.is_none() {
                        continue; // limit reached: discard the rest
                    }
                    samples.extend_from_slice(&scratch[..n]);
                }
                if on_limit.is_some() && started.elapsed() >= max_duration {
                    if let Some(cb) = on_limit.take() {
                        cb();
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            drop(stream);
            // Drain what the callback produced before the stream stopped.
            loop {
                let n = cons.pop_slice(&mut scratch);
                if n == 0 || on_limit.is_none() {
                    break;
                }
                samples.extend_from_slice(&scratch[..n]);
            }
            if overflow.load(Ordering::Relaxed) {
                log::warn!("dictation: capture ring buffer overflowed; some audio was dropped");
            }
            Ok(Captured { samples, sample_rate, device_name })
        })
        .map_err(|e| crate::i18n::trf("Aufnahme konnte nicht gestartet werden: {0}", &[&e]))?;

    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(ActiveCapture { stop, join: Some(join) }),
        Ok(Err(e)) => {
            let _ = join.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::SeqCst);
            Err(crate::i18n::tr("Das Mikrofon reagiert nicht."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_suffixes_are_stripped() {
        assert_eq!(base_device_name("Mikrofonarray (Intel Smart Sound) (input)"), "Mikrofonarray (Intel Smart Sound)");
        assert_eq!(base_device_name(" Externes Mikrofon (Realtek(R) Audio) "), "Externes Mikrofon (Realtek(R) Audio)");
    }

    #[test]
    fn peak_detects_silence() {
        let c = Captured { samples: vec![0.0, -0.0005, 0.001], sample_rate: 16_000, device_name: "x".into() };
        assert!(c.peak() < NO_SIGNAL_PEAK);
        let c = Captured { samples: vec![0.0, -0.2, 0.1], sample_rate: 16_000, device_name: "x".into() };
        assert!((c.peak() - 0.2).abs() < 1e-6);
    }
}
