//! System-wide dictation ("Diktieren").
//!
//! Hold (or toggle) a global hotkey, speak, and the text is transcribed
//! locally with the already loaded meeting engine (Parakeet, or Whisper when
//! selected) and pasted into the focused application.
//!
//! The overall design — global shortcut -> microphone capture -> VAD trimming
//! -> local transcription -> clipboard paste with restore, plus a small
//! recording overlay — is adapted from Handy (https://github.com/cjpais/Handy,
//! Copyright (c) 2025 CJ Pais, MIT License). See THIRD_PARTY_NOTICES.md.
//!
//! Privacy: dictation audio is kept in memory only and dropped after
//! transcription; the last texts are kept in memory only (never on disk), and
//! logs never contain dictated text.

pub mod audio_prep;
pub mod capture;
pub mod hotkey;
pub mod overlay;
pub mod paste;
pub mod settings;
pub mod state;

use once_cell::sync::{Lazy, OnceCell};
use serde::Serialize;
use settings::DictationSettings;
use state::{Action, Input, Phase};
use std::collections::VecDeque;
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// Upper bound for one dictation (memory stays well below 100 MB).
const MAX_RECORDING: Duration = Duration::from_secs(5 * 60);
const HISTORY_LEN: usize = 5;

pub const EVENT_STATE: &str = "dictation-state";
pub const EVENT_RESULT: &str = "dictation-result";
pub const EVENT_NOTICE: &str = "dictation-notice";

const MSG_MEETING_ACTIVE: &str =
    "Während einer Besprechungsaufnahme ist Diktieren nicht möglich.";
const MSG_TOO_SHORT: &str =
    "Zu kurz. Halten Sie die Tastenkombination gedrückt, während Sie sprechen.";
const MSG_NO_SPEECH: &str = "Es wurde keine Sprache erkannt.";
const MSG_PASTE_FAILED: &str =
    "Der Text konnte nicht eingefügt werden. Er liegt in der Zwischenablage (Strg+V).";

enum Msg {
    Key(Input),
    Finished,
}

static SETTINGS: Lazy<RwLock<DictationSettings>> =
    Lazy::new(|| RwLock::new(DictationSettings::default()));
static HISTORY: Mutex<VecDeque<HistoryEntry>> = Mutex::new(VecDeque::new());
static INPUT_TX: OnceCell<UnboundedSender<Msg>> = OnceCell::new();
static PHASE: Mutex<Phase> = Mutex::new(Phase::Idle);
static HOTKEY_STATUS: Mutex<HotkeyStatus> = Mutex::new(HotkeyStatus {
    registered: None,
    error: None,
    paused: false,
});

struct HotkeyStatus {
    registered: Option<Shortcut>,
    error: Option<String>,
    paused: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: u64,
    pub text: String,
    pub created_at: String,
    pub improved: bool,
    /// `pasted` or `clipboard`
    pub delivery: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStatus {
    pub phase: Phase,
    pub settings: DictationSettings,
    pub hotkey_label: String,
    pub hotkey_active: bool,
    pub hotkey_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NoticePayload<'a> {
    /// `info`, `error` or `offline`
    kind: &'a str,
    message: &'a str,
}

fn current_settings() -> DictationSettings {
    SETTINGS.read().map(|s| s.clone()).unwrap_or_default()
}

fn set_phase<R: Runtime>(app: &AppHandle<R>, phase: Phase) {
    *PHASE.lock().unwrap_or_else(|e| e.into_inner()) = phase;
    let _ = app.emit(EVENT_STATE, phase);
}

fn notify<R: Runtime>(app: &AppHandle<R>, kind: &str, message: &str, overlay_too: bool) {
    // Messages are written in German and shown in the interface language.
    let message = crate::i18n::tr(message);
    let message = message.as_str();
    let _ = app.emit(EVENT_NOTICE, NoticePayload { kind, message });
    if overlay_too {
        overlay::notice(app, message);
    }
}

fn send(msg: Msg) {
    if let Some(tx) = INPUT_TX.get() {
        let _ = tx.send(msg);
    }
}

// ---------------------------------------------------------------------------
// Hotkey registration
// ---------------------------------------------------------------------------

fn register_hotkey<R: Runtime>(app: &AppHandle<R>, accelerator: &str) -> Result<Shortcut, String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|_| crate::i18n::tr("Diese Tastenkombination wird nicht unterstützt."))?;
    app.global_shortcut()
        .on_shortcut(shortcut, |_app, _shortcut, event| {
            // Runs on the event-loop thread: only forward, never block here.
            let input = match event.state {
                ShortcutState::Pressed => Input::Pressed,
                ShortcutState::Released => Input::Released,
            };
            send(Msg::Key(input));
        })
        .map_err(|e| {
            log::warn!("dictation: hotkey registration failed: {}", e);
            crate::i18n::tr("Die Tastenkombination ist bereits von einem anderen Programm belegt. Bitte wählen Sie eine andere.")
        })?;
    Ok(shortcut)
}

fn unregister_current<R: Runtime>(app: &AppHandle<R>) {
    let mut status = HOTKEY_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sc) = status.registered.take() {
        if let Err(e) = app.global_shortcut().unregister(sc) {
            log::warn!("dictation: could not unregister hotkey: {}", e);
        }
    }
}

/// (Re-)register `accelerator`. On failure nothing is registered and the
/// error is remembered for the status view.
fn apply_hotkey<R: Runtime>(app: &AppHandle<R>, accelerator: &str) -> Result<(), String> {
    unregister_current(app);
    let result = register_hotkey(app, accelerator);
    let mut status = HOTKEY_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    match result {
        Ok(sc) => {
            status.registered = Some(sc);
            status.error = None;
            Ok(())
        }
        Err(e) => {
            status.error = Some(e.clone());
            Err(e)
        }
    }
}

// ---------------------------------------------------------------------------
// Start-up and controller loop
// ---------------------------------------------------------------------------

/// Load settings, register the global hotkey and create the overlay.
/// Called from `lib.rs` setup so the hotkey works while the window is hidden.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let loaded = settings::load(app);
    let valid = match hotkey::parse_hotkey(&loaded.hotkey) {
        Ok(hk) => DictationSettings { hotkey: hk.accelerator, ..loaded },
        Err(_) => {
            log::warn!("dictation: stored hotkey invalid, falling back to default");
            DictationSettings { hotkey: hotkey::DEFAULT_HOTKEY.to_string(), ..loaded }
        }
    };
    if let Ok(mut s) = SETTINGS.write() {
        *s = valid.clone();
    }

    let (tx, mut rx) = unbounded_channel::<Msg>();
    if INPUT_TX.set(tx).is_err() {
        log::warn!("dictation: init called twice");
        return;
    }

    overlay::create(app);

    match apply_hotkey(app, &valid.hotkey) {
        Ok(()) => log::info!("dictation: global hotkey registered"),
        Err(e) => log::warn!("dictation: global hotkey not active: {}", e),
    }

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut capture: Option<capture::ActiveCapture> = None;
        while let Some(msg) = rx.recv().await {
            let phase = *PHASE.lock().unwrap_or_else(|e| e.into_inner());
            let input = match msg {
                Msg::Finished => {
                    set_phase(&app, Phase::Idle);
                    continue;
                }
                Msg::Key(input) => input,
            };
            let settings = current_settings();
            let meeting_active = crate::audio::is_recording().await;
            match state::decide(phase, settings.mode, input, meeting_active) {
                Action::Nothing => {}
                Action::RefuseBusy => {
                    log::debug!("dictation: still processing, hotkey ignored");
                }
                Action::RefuseMeetingActive => {
                    notify(&app, "info", MSG_MEETING_ACTIVE, true);
                }
                Action::StartRecording => {
                    set_phase(&app, Phase::Recording);
                    overlay::show(&app, overlay::OverlayState::Recording);
                    let mic = crate::audio::recording_preferences::load_recording_preferences(&app)
                        .await
                        .ok()
                        .and_then(|p| p.preferred_mic_device);
                    let started = tokio::task::spawn_blocking(move || {
                        capture::start(mic, MAX_RECORDING, || send(Msg::Key(Input::LimitReached)))
                    })
                    .await
                    .unwrap_or_else(|_| Err(crate::i18n::tr("Das Mikrofon kann nicht geöffnet werden.")));
                    match started {
                        Ok(c) => capture = Some(c),
                        Err(e) => {
                            set_phase(&app, Phase::Idle);
                            notify(&app, "error", &e, true);
                        }
                    }
                }
                Action::StopAndTranscribe => {
                    let Some(active) = capture.take() else {
                        set_phase(&app, Phase::Idle);
                        overlay::hide(&app);
                        continue;
                    };
                    set_phase(&app, Phase::Processing);
                    overlay::show(&app, overlay::OverlayState::Transcribing);
                    let app2 = app.clone();
                    tauri::async_runtime::spawn(async move {
                        process(&app2, active, settings).await;
                        send(Msg::Finished);
                    });
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Processing: audio -> text -> (improve) -> paste
// ---------------------------------------------------------------------------

const MSG_WHISPER_TOO_SLOW: &str = "Die Spracherkennung dauert auf diesem Computer zu lange. Bitte unter Einstellungen → Diktiersprache „Automatisch“ wählen.";

/// Language sent with "Mit KI verbessern": the fixed dictation language, or
/// "auto" (the AI keeps the language of the text).
fn improve_language(preference: Option<String>) -> String {
    match preference.as_deref().map(str::trim) {
        Some(l) if !l.is_empty() && l != "auto" && l != "auto-translate" => l.to_string(),
        _ => "auto".to_string(),
    }
}

/// How long a Whisper dictation may take: 90 s, or 4× the audio length.
fn whisper_time_limit(audio_secs: f64) -> std::time::Duration {
    std::time::Duration::from_secs_f64((audio_secs * 4.0).max(90.0))
}

async fn transcribe<R: Runtime>(app: &AppHandle<R>, samples: Vec<f32>) -> Result<String, String> {
    use crate::audio::transcription::{
        get_or_init_transcription_engine, validate_transcription_model_ready, TranscriptionEngine,
    };
    if app.try_state::<crate::state::AppState>().is_none() {
        return Err(crate::i18n::tr("Bitte schließen Sie zuerst die Einrichtung ab."));
    }
    validate_transcription_model_ready(app).await.map_err(|e| {
        log::warn!("dictation: no transcription model ready: {}", e);
        crate::i18n::tr("Es ist kein Spracherkennungsmodell geladen. Bitte laden Sie unter Einstellungen ein Modell herunter.")
    })?;
    let engine = get_or_init_transcription_engine(app).await.map_err(|e| {
        log::warn!("dictation: engine unavailable: {}", e);
        crate::i18n::tr("Die Spracherkennung ist nicht bereit.")
    })?;
    let failed = |e: String| {
        log::warn!("dictation: transcription failed: {}", e);
        crate::i18n::tr("Die Spracherkennung ist fehlgeschlagen. Bitte erneut versuchen.")
    };
    match engine {
        TranscriptionEngine::Parakeet(e) => e.transcribe_audio(samples).await.map_err(|e| failed(e.to_string())),
        TranscriptionEngine::Whisper(e) => {
            // Whisper runs on the CPU and can be slow; run it in its own task so a
            // stuck or very slow run ends with a clear message instead of an
            // overlay that says "Wird erkannt…" forever.
            let audio_secs = samples.len() as f64 / 16000.0;
            let limit = whisper_time_limit(audio_secs);
            let language = crate::get_language_preference_internal();
            let started = std::time::Instant::now();
            let job = tauri::async_runtime::spawn(async move { e.transcribe_audio(samples, language).await });
            match tokio::time::timeout(limit, job).await {
                Ok(Ok(result)) => {
                    log::info!(
                        "dictation: whisper took {:.1}s for {:.1}s of audio",
                        started.elapsed().as_secs_f64(),
                        audio_secs
                    );
                    result.map_err(|e| failed(e.to_string()))
                }
                Ok(Err(e)) => Err(failed(e.to_string())),
                Err(_) => {
                    log::warn!(
                        "dictation: whisper gave no result within {}s ({:.1}s of audio)",
                        limit.as_secs(),
                        audio_secs
                    );
                    Err(crate::i18n::tr(MSG_WHISPER_TOO_SLOW))
                }
            }
        }
        TranscriptionEngine::Provider(p) => p
            .transcribe(samples, crate::get_language_preference_internal())
            .await
            .map(|r| r.text)
            .map_err(|e| failed(e.to_string())),
    }
}

/// User-facing hint when no speech was found, depending on whether the
/// microphone delivered any signal at all.
fn no_speech_message(device_name: &str, peak: f32) -> String {
    if peak < capture::NO_SIGNAL_PEAK {
        crate::i18n::trf(
            "Vom Mikrofon „{0}“ kommt kein Ton. Bitte wählen Sie unter Diktieren → Mikrofon das richtige Mikrofon und prüfen Sie, ob es stummgeschaltet ist.",
            &[&device_name],
        )
    } else {
        crate::i18n::trf("{0} (Mikrofon: {1})", &[&crate::i18n::tr(MSG_NO_SPEECH), &device_name])
    }
}

async fn process<R: Runtime>(app: &AppHandle<R>, active: capture::ActiveCapture, settings: DictationSettings) {
    let prepared = tokio::task::spawn_blocking(move || {
        active.finish().map(|captured| {
            let device = captured.device_name.clone();
            let peak = captured.peak();
            // Levels only, never content.
            log::info!(
                "dictation: captured {:.1}s from '{}', peak {:.4}",
                captured.samples.len() as f32 / captured.sample_rate.max(1) as f32,
                device,
                peak
            );
            (audio_prep::prepare(captured), device, peak)
        })
    })
    .await;
    let samples = match prepared {
        Ok(Ok((audio_prep::Prepared::Speech(s), _, _))) => s,
        Ok(Ok((audio_prep::Prepared::TooShort, _, _))) => return notify(app, "info", MSG_TOO_SHORT, true),
        Ok(Ok((audio_prep::Prepared::NoSpeech, device, peak))) => {
            return notify(app, "info", &no_speech_message(&device, peak), true)
        }
        Ok(Err(e)) => return notify(app, "error", &e, true),
        Err(_) => return notify(app, "error", "Die Aufnahme konnte nicht verarbeitet werden.", true),
    };
    // `samples` is dropped at the end of this function; nothing is written to disk.

    let raw = match transcribe(app, samples).await {
        Ok(t) => t.trim().to_string(),
        Err(e) => return notify(app, "error", &e, true),
    };
    if raw.is_empty() {
        return notify(app, "info", MSG_NO_SPEECH, true);
    }

    let (text, improved) = if settings.improve_with_ai {
        overlay::show(app, overlay::OverlayState::Improving);
        match crate::diktat::client::run_task(
            "verbessern",
            &raw,
            &improve_language(crate::get_language_preference_internal()),
            Some(settings.improve_style.as_str()),
        )
        .await {
            Ok(r) if !r.trim().is_empty() => (r.trim().to_string(), true),
            Ok(_) => (raw, false),
            Err(msg) => {
                let kind = if msg == crate::diktat::client::offline_message() { "offline" } else { "error" };
                notify(app, kind, &msg, false);
                (raw, false)
            }
        }
    } else {
        (raw, false)
    };

    overlay::hide(app);

    let delivery = if settings.clipboard_only {
        match paste::copy_to_clipboard(&text) {
            Ok(()) => "clipboard",
            Err(e) => {
                log::warn!("dictation: clipboard write failed: {}", e);
                notify(app, "error", "Der Text konnte nicht in die Zwischenablage kopiert werden.", true);
                "none"
            }
        }
    } else {
        let uses_shift = hotkey::parse_hotkey(&settings.hotkey).map(|h| h.uses_shift).unwrap_or(false);
        let app_keys = app.clone();
        let to_paste = text.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut keys = paste::EnigoKeys { app: app_keys };
            paste::paste_with_restore(
                &mut paste::SystemClipboard,
                &mut keys,
                &mut paste::ThreadSleep,
                &to_paste,
                uses_shift,
                paste::PasteTiming::default(),
            )
        })
        .await
        .unwrap_or_else(|_| Err("paste task failed".to_string()));
        match result {
            Ok(()) => "pasted",
            Err(e) => {
                log::warn!("dictation: paste failed: {}", e);
                match paste::copy_to_clipboard(&text) {
                    Ok(()) => {
                        notify(app, "error", MSG_PASTE_FAILED, true);
                        "clipboard"
                    }
                    Err(_) => {
                        notify(app, "error", "Der Text konnte nicht eingefügt werden.", true);
                        "none"
                    }
                }
            }
        }
    };

    let entry = push_history(text, improved, delivery);
    let _ = app.emit(EVENT_RESULT, entry);
}

fn push_history(text: String, improved: bool, delivery: &str) -> HistoryEntry {
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let entry = HistoryEntry {
        id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
        text,
        created_at: chrono::Local::now().to_rfc3339(),
        improved,
        delivery: delivery.to_string(),
    };
    let mut h = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    h.push_front(entry.clone());
    h.truncate(HISTORY_LEN);
    entry
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

fn status() -> DictationStatus {
    let settings = current_settings();
    let hs = HOTKEY_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    DictationStatus {
        phase: *PHASE.lock().unwrap_or_else(|e| e.into_inner()),
        hotkey_label: hotkey::parse_hotkey(&settings.hotkey)
            .map(|h| h.label)
            .unwrap_or_else(|_| settings.hotkey.clone()),
        hotkey_active: hs.registered.is_some() && !hs.paused,
        hotkey_error: hs.error.clone(),
        settings,
    }
}

#[tauri::command]
pub fn dictation_get_status() -> DictationStatus {
    status()
}

/// Save settings. A changed hotkey is validated and registered first; if that
/// fails the previous hotkey stays active and a German error is returned.
#[tauri::command]
pub fn dictation_update_settings<R: Runtime>(
    app: AppHandle<R>,
    settings: DictationSettings,
) -> Result<DictationStatus, String> {
    let parsed = hotkey::parse_hotkey(&settings.hotkey)?;
    let new = DictationSettings { hotkey: parsed.accelerator, ..settings };
    let old = current_settings();

    if new.hotkey != old.hotkey || HOTKEY_STATUS.lock().map(|s| s.registered.is_none()).unwrap_or(true) {
        if let Err(e) = apply_hotkey(&app, &new.hotkey) {
            // Restore the previous, working hotkey.
            if apply_hotkey(&app, &old.hotkey).is_ok() {
                if let Ok(mut s) = HOTKEY_STATUS.lock() {
                    s.error = None;
                }
            }
            return Err(e);
        }
    }
    if let Ok(mut s) = HOTKEY_STATUS.lock() {
        s.paused = false;
    }

    settings::save(&app, &new)?;
    if let Ok(mut s) = SETTINGS.write() {
        *s = new;
    }
    Ok(status())
}

/// Check a hotkey without saving it (for the input field).
#[tauri::command]
pub fn dictation_check_hotkey(hotkey: String) -> Result<hotkey::Hotkey, String> {
    hotkey::parse_hotkey(&hotkey)
}

/// Temporarily disable the global hotkey while the user records a new one
/// in the settings page.
#[tauri::command]
pub fn dictation_pause_hotkey<R: Runtime>(app: AppHandle<R>, paused: bool) -> Result<DictationStatus, String> {
    if paused {
        unregister_current(&app);
        if let Ok(mut s) = HOTKEY_STATUS.lock() {
            s.paused = true;
        }
    } else {
        let accel = current_settings().hotkey;
        let registered = HOTKEY_STATUS.lock().map(|s| s.registered.is_some()).unwrap_or(false);
        if let Ok(mut s) = HOTKEY_STATUS.lock() {
            s.paused = false;
        }
        if !registered {
            apply_hotkey(&app, &accel)?;
        }
    }
    Ok(status())
}

#[tauri::command]
pub fn dictation_get_history() -> Vec<HistoryEntry> {
    HISTORY
        .lock()
        .map(|h| h.iter().cloned().collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn dictation_clear_history() {
    if let Ok(mut h) = HISTORY.lock() {
        h.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn improve_language_uses_fixed_dictation_language() {
        assert_eq!(improve_language(Some("fr".into())), "fr");
        assert_eq!(improve_language(Some("auto".into())), "auto");
        assert_eq!(improve_language(None), "auto");
    }

    #[test]
    fn whisper_time_limit_grows_with_long_audio() {
        assert_eq!(whisper_time_limit(5.0).as_secs(), 90);
        assert_eq!(whisper_time_limit(60.0).as_secs(), 240);
    }

    #[test]
    fn history_keeps_last_five_newest_first() {
        dictation_clear_history();
        for i in 0..7 {
            push_history(format!("t{}", i), false, "pasted");
        }
        let h = dictation_get_history();
        assert_eq!(h.len(), 5);
        assert_eq!(h[0].text, "t6");
        assert_eq!(h[4].text, "t2");
        dictation_clear_history();
        assert!(dictation_get_history().is_empty());
    }
}
