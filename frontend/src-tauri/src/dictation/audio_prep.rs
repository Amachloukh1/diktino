//! Turn captured microphone audio into model input: mono 16 kHz, silence
//! trimmed with the same Silero VAD the meeting pipeline uses
//! (`audio::vad::get_speech_chunks`). Trimming leading/trailing silence follows
//! Handy's approach (MIT); short clips are padded because Whisper/Parakeet
//! behave poorly on sub-second input.

use super::capture::Captured;

pub const TARGET_RATE: u32 = 16_000;
/// Presses shorter than this are treated as accidental.
pub const MIN_RECORDING_MS: u64 = 300;
/// Pad speech to at least this length before transcription.
pub const MIN_MODEL_INPUT_MS: u64 = 1_000;
/// VAD redemption time: bridges short pauses between words/sentences.
const VAD_REDEMPTION_MS: u32 = 600;
/// Below this RMS a clip without VAD speech is treated as silence.
const SILENCE_RMS: f32 = 0.004;

#[derive(Debug, PartialEq)]
pub enum Prepared {
    Speech(Vec<f32>),
    TooShort,
    NoSpeech,
}

fn ms_to_samples(ms: u64) -> usize {
    (TARGET_RATE as u64 * ms / 1000) as usize
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

fn pad_to_min(mut samples: Vec<f32>) -> Vec<f32> {
    let min = ms_to_samples(MIN_MODEL_INPUT_MS);
    if samples.len() < min {
        samples.resize(min, 0.0);
    }
    samples
}

/// Decide what to transcribe from 16 kHz audio and the VAD result.
/// `vad` is `Err` when the VAD could not run; then the whole clip is used
/// unless it is plainly silent.
pub fn select_speech(full_16k: Vec<f32>, vad: Result<Vec<Vec<f32>>, String>) -> Prepared {
    if full_16k.len() < ms_to_samples(MIN_RECORDING_MS) {
        return Prepared::TooShort;
    }
    match vad {
        Ok(segments) => {
            let speech: Vec<f32> = segments.into_iter().flatten().collect();
            if !speech.is_empty() {
                return Prepared::Speech(pad_to_min(speech));
            }
            // VAD can miss a single short word; keep clearly audible clips.
            if rms(&full_16k) >= SILENCE_RMS * 4.0 {
                Prepared::Speech(pad_to_min(full_16k))
            } else {
                Prepared::NoSpeech
            }
        }
        Err(e) => {
            log::warn!("dictation: VAD unavailable ({}), using untrimmed audio", e);
            if rms(&full_16k) < SILENCE_RMS {
                Prepared::NoSpeech
            } else {
                Prepared::Speech(pad_to_min(full_16k))
            }
        }
    }
}

/// Resample + VAD. CPU-bound; call from a blocking task.
pub fn prepare(captured: Captured) -> Prepared {
    let Captured { samples, sample_rate, .. } = captured;
    let full = if sample_rate == TARGET_RATE {
        samples
    } else {
        match crate::audio::audio_processing::resample(&samples, sample_rate, TARGET_RATE) {
            Ok(r) => r,
            Err(e) => {
                log::warn!("dictation: resampling failed: {}", e);
                return Prepared::NoSpeech;
            }
        }
    };
    if full.len() < ms_to_samples(MIN_RECORDING_MS) {
        return Prepared::TooShort;
    }
    let vad = crate::audio::vad::get_speech_chunks(&full, VAD_REDEMPTION_MS)
        .map(|segs| segs.into_iter().map(|s| s.samples).collect::<Vec<_>>())
        .map_err(|e| e.to_string());
    select_speech(full, vad)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: u64, amp: f32) -> Vec<f32> {
        (0..ms_to_samples(ms))
            .map(|i| amp * (i as f32 * 0.05).sin())
            .collect()
    }

    #[test]
    fn short_press_is_too_short() {
        assert_eq!(select_speech(tone(100, 0.5), Ok(vec![])), Prepared::TooShort);
    }

    #[test]
    fn vad_segments_are_concatenated_and_padded() {
        let seg = tone(400, 0.3);
        match select_speech(tone(2000, 0.3), Ok(vec![seg.clone(), seg])) {
            Prepared::Speech(s) => assert_eq!(s.len(), ms_to_samples(MIN_MODEL_INPUT_MS)),
            other => panic!("unexpected {:?}", other),
        }
        let long = tone(1500, 0.3);
        match select_speech(tone(2000, 0.3), Ok(vec![long.clone()])) {
            Prepared::Speech(s) => assert_eq!(s.len(), long.len()),
            other => panic!("unexpected {:?}", other),
        }
    }

    #[test]
    fn silence_without_vad_speech_is_rejected() {
        assert_eq!(select_speech(vec![0.0; 32_000], Ok(vec![])), Prepared::NoSpeech);
        assert_eq!(
            select_speech(vec![0.0; 32_000], Err("no ort".into())),
            Prepared::NoSpeech
        );
    }

    #[test]
    fn audible_clip_survives_vad_miss_or_failure() {
        assert!(matches!(select_speech(tone(800, 0.3), Ok(vec![])), Prepared::Speech(_)));
        assert!(matches!(
            select_speech(tone(800, 0.3), Err("no ort".into())),
            Prepared::Speech(_)
        ));
    }
}
