//! Pure state machine for the dictation hotkey.
//!
//! Push-to-talk / toggle handling is adapted from Handy
//! (https://github.com/cjpais/Handy, MIT, `transcription_coordinator.rs`),
//! reduced to the two modes offered here. It has no side effects so it can be
//! unit-tested; the controller in `mod.rs` performs the returned actions.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ActivationMode {
    /// Record while the hotkey is held down ("Gedrückt halten").
    #[default]
    Hold,
    /// First press starts, second press stops ("Umschalten").
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Idle,
    /// Microphone is being opened or is recording.
    Recording,
    /// Transcribing / improving / pasting.
    Processing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Pressed,
    Released,
    /// Maximum recording length reached.
    LimitReached,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Nothing,
    StartRecording,
    StopAndTranscribe,
    /// A meeting recording is running; dictation must not start.
    RefuseMeetingActive,
    /// Still processing the previous dictation.
    RefuseBusy,
}

/// Decide what to do for `input` in `phase`.
pub fn decide(phase: Phase, mode: ActivationMode, input: Input, meeting_active: bool) -> Action {
    match (phase, input) {
        (Phase::Idle, Input::Pressed) => {
            if meeting_active {
                Action::RefuseMeetingActive
            } else {
                Action::StartRecording
            }
        }
        (Phase::Idle, _) => Action::Nothing,

        (Phase::Recording, Input::LimitReached) => Action::StopAndTranscribe,
        (Phase::Recording, Input::Pressed) => match mode {
            // Auto-repeat while the key is held.
            ActivationMode::Hold => Action::Nothing,
            ActivationMode::Toggle => Action::StopAndTranscribe,
        },
        (Phase::Recording, Input::Released) => match mode {
            ActivationMode::Hold => Action::StopAndTranscribe,
            // Release of the press that started the recording.
            ActivationMode::Toggle => Action::Nothing,
        },

        (Phase::Processing, Input::Pressed) => Action::RefuseBusy,
        (Phase::Processing, _) => Action::Nothing,
    }
}

/// Phase after an action has been carried out successfully.
pub fn phase_after(phase: Phase, action: Action) -> Phase {
    match action {
        Action::StartRecording => Phase::Recording,
        Action::StopAndTranscribe => Phase::Processing,
        _ => phase,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ActivationMode::*;
    use Input::*;

    fn run(mode: ActivationMode, inputs: &[Input]) -> Vec<Action> {
        let mut phase = Phase::Idle;
        inputs
            .iter()
            .map(|i| {
                let a = decide(phase, mode, *i, false);
                phase = phase_after(phase, a);
                a
            })
            .collect()
    }

    #[test]
    fn hold_mode_records_while_pressed() {
        assert_eq!(
            run(Hold, &[Pressed, Pressed, Pressed, Released]),
            vec![
                Action::StartRecording,
                Action::Nothing,
                Action::Nothing,
                Action::StopAndTranscribe
            ]
        );
    }

    #[test]
    fn toggle_mode_needs_second_press() {
        assert_eq!(
            run(Toggle, &[Pressed, Released, Pressed, Released]),
            vec![
                Action::StartRecording,
                Action::Nothing,
                Action::StopAndTranscribe,
                Action::Nothing
            ]
        );
    }

    #[test]
    fn stray_release_in_idle_is_ignored() {
        assert_eq!(run(Hold, &[Released]), vec![Action::Nothing]);
        assert_eq!(run(Toggle, &[LimitReached]), vec![Action::Nothing]);
    }

    #[test]
    fn limit_stops_recording_in_both_modes() {
        for mode in [Hold, Toggle] {
            assert_eq!(
                run(mode, &[Pressed, LimitReached, Released]),
                vec![Action::StartRecording, Action::StopAndTranscribe, Action::Nothing]
            );
        }
    }

    #[test]
    fn busy_while_processing() {
        assert_eq!(
            decide(Phase::Processing, Hold, Pressed, false),
            Action::RefuseBusy
        );
        assert_eq!(decide(Phase::Processing, Toggle, Released, false), Action::Nothing);
    }

    #[test]
    fn meeting_recording_blocks_start_only() {
        assert_eq!(
            decide(Phase::Idle, Hold, Pressed, true),
            Action::RefuseMeetingActive
        );
        // An already running dictation can still be stopped.
        assert_eq!(
            decide(Phase::Recording, Hold, Released, true),
            Action::StopAndTranscribe
        );
        assert_eq!(phase_after(Phase::Idle, Action::RefuseMeetingActive), Phase::Idle);
    }
}
