//! Live input-level meter for the device pickers ("Pegel testen").
//!
//! Diktino: upstream emitted simulated levels here, which made a silent
//! or wrong microphone look fine. This version opens each requested input
//! device with cpal (shared mode, so it can run next to other apps) and emits
//! the real RMS/peak every 100 ms on the `audio-levels` event. Only levels
//! leave this module; no audio is stored. Monitoring stops by itself after
//! two minutes so a forgotten meter never keeps the microphone open.

use anyhow::Result;
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use log::{error, info, warn};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Runtime};

#[derive(Debug, Serialize, Clone)]
pub struct AudioLevelData {
    pub device_name: String,
    pub device_type: String, // "input" or "output"
    pub rms_level: f32,     // RMS level (0.0 to 1.0)
    pub peak_level: f32,    // Peak level (0.0 to 1.0)
    pub is_active: bool,    // Whether audio is being detected
}

#[derive(Debug, Serialize, Clone)]
pub struct AudioLevelUpdate {
    pub timestamp: u64,
    pub levels: Vec<AudioLevelData>,
}

const MAX_MONITORING: Duration = Duration::from_secs(120);
const ACTIVE_RMS: f32 = 0.01;

/// Incremented on every start/stop; a monitor thread runs only while the
/// generation it was started with is current.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static IS_MONITORING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Meter {
    peak_bits: AtomicU32,
    sum_sq_bits: AtomicU32,
    count: AtomicU32,
}

impl Meter {
    fn add(&self, v: f32) {
        let a = v.abs();
        let _ = self.peak_bits.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |b| {
            (a > f32::from_bits(b)).then(|| a.to_bits())
        });
        let _ = self.sum_sq_bits.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |b| {
            Some((f32::from_bits(b) + a * a).to_bits())
        });
        self.count.fetch_add(1, Ordering::Relaxed);
    }

    /// (rms, peak) since the last call; resets the meter.
    fn take(&self) -> (f32, f32) {
        let peak = f32::from_bits(self.peak_bits.swap(0, Ordering::Relaxed));
        let sum = f32::from_bits(self.sum_sq_bits.swap(0, Ordering::Relaxed));
        let n = self.count.swap(0, Ordering::Relaxed);
        let rms = if n == 0 { 0.0 } else { (sum / n as f32).sqrt() };
        (rms.min(1.0), peak.min(1.0))
    }
}

fn build<T>(device: &cpal::Device, config: &cpal::StreamConfig, meter: Arc<Meter>) -> Option<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                for frame in data.chunks(channels) {
                    let sum: f32 = frame.iter().map(|s| s.to_sample::<f32>()).sum();
                    meter.add(sum / frame.len() as f32);
                }
            },
            |err| warn!("level monitor: stream error: {}", err),
            None,
        )
        .map_err(|e| warn!("level monitor: cannot open stream: {}", e))
        .ok()
}

fn open(name: &str, meter: Arc<Meter>) -> Option<cpal::Stream> {
    let device = crate::dictation::capture::find_named_device(name)?;
    let supported = device.default_input_config().ok()?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, meter),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, meter),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, meter),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, meter),
        cpal::SampleFormat::F64 => build::<f64>(&device, &config, meter),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}

/// Start audio level monitoring for the given input devices.
pub async fn start_monitoring<R: Runtime>(app_handle: AppHandle<R>, device_names: Vec<String>) -> Result<()> {
    info!("Starting audio level monitoring for {} device(s)", device_names.len());
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    IS_MONITORING.store(true, Ordering::SeqCst);

    // cpal streams are not Send on every platform: own them on one thread.
    std::thread::Builder::new()
        .name("level-monitor".into())
        .spawn(move || {
            let meters: Vec<(String, Arc<Meter>, Option<cpal::Stream>)> = device_names
                .into_iter()
                .map(|name| {
                    let meter = Arc::new(Meter::default());
                    let stream = open(&name, meter.clone());
                    if stream.is_none() {
                        warn!("level monitor: device could not be opened");
                    }
                    (name, meter, stream)
                })
                .collect();
            let started = Instant::now();
            while GENERATION.load(Ordering::SeqCst) == generation && started.elapsed() < MAX_MONITORING {
                std::thread::sleep(Duration::from_millis(100));
                let levels = meters
                    .iter()
                    .map(|(name, meter, stream)| {
                        let (rms, peak) = if stream.is_some() { meter.take() } else { (0.0, 0.0) };
                        AudioLevelData {
                            device_name: name.clone(),
                            device_type: "input".to_string(),
                            rms_level: rms,
                            peak_level: peak,
                            is_active: rms >= ACTIVE_RMS,
                        }
                    })
                    .collect();
                let update = AudioLevelUpdate {
                    timestamp: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64,
                    levels,
                };
                if let Err(e) = app_handle.emit("audio-levels", &update) {
                    error!("Failed to emit audio levels: {}", e);
                    break;
                }
            }
            drop(meters); // closes the streams
            if GENERATION.load(Ordering::SeqCst) == generation {
                IS_MONITORING.store(false, Ordering::SeqCst);
            }
            info!("Audio level monitoring ended");
        })?;
    Ok(())
}

/// Stop audio level monitoring
pub async fn stop_monitoring() -> Result<()> {
    info!("Stopping audio level monitoring");
    GENERATION.fetch_add(1, Ordering::SeqCst);
    IS_MONITORING.store(false, Ordering::SeqCst);
    Ok(())
}

/// Check if currently monitoring
pub fn is_monitoring() -> bool {
    IS_MONITORING.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_reports_rms_and_peak_and_resets() {
        let m = Meter::default();
        for v in [0.5f32, -0.5, 0.5, -0.5] {
            m.add(v);
        }
        let (rms, peak) = m.take();
        assert!((rms - 0.5).abs() < 1e-6);
        assert!((peak - 0.5).abs() < 1e-6);
        assert_eq!(m.take(), (0.0, 0.0));
    }
}
