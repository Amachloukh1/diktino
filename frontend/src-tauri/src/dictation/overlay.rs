//! Small always-on-top pill shown while dictating ("Aufnahme…",
//! "Wird erkannt…"). Window setup (non-focusable, transparent, no taskbar
//! entry, bottom centre, hidden until needed) is adapted from Handy's
//! `overlay.rs` (https://github.com/cjpais/Handy, MIT).
//!
//! The page is a static file (`public/dictation-overlay.html`) without IPC
//! permissions; state is pushed with `eval`, so the overlay window needs no
//! capability.

use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "dictation-overlay";
const WIDTH: f64 = 260.0;
const HEIGHT: f64 = 52.0;
/// Distance from the bottom screen edge (clears the Windows taskbar).
const BOTTOM_OFFSET: f64 = 80.0;
const NOTICE_MS: u64 = 3_000;

static GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayState {
    Recording,
    Transcribing,
    Improving,
}

impl OverlayState {
    fn key(self) -> &'static str {
        match self {
            OverlayState::Recording => "recording",
            OverlayState::Transcribing => "transcribing",
            OverlayState::Improving => "improving",
        }
    }
}

/// Create the hidden overlay window. Called once at start-up.
pub fn create<R: Runtime>(app: &AppHandle<R>) {
    if app.get_webview_window(LABEL).is_some() {
        return;
    }
    let builder = WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::App("dictation-overlay.html".into()),
    )
    .title("Diktino")
    .inner_size(WIDTH, HEIGHT)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .closable(false)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focusable(false)
    .focused(false)
    .visible(false);

    match builder.build() {
        Ok(window) => {
            // On Linux the GTK window only exists once it is shown; calling this on the
            // hidden window panics inside tao. There it is set in `present` instead.
            #[cfg(not(target_os = "linux"))]
            let _ = window.set_ignore_cursor_events(true);
            #[cfg(target_os = "linux")]
            let _ = &window;
            log::info!("dictation: overlay window created (hidden)");
        }
        Err(e) => log::warn!("dictation: could not create overlay window: {}", e),
    }
}

fn position<R: Runtime>(app: &AppHandle<R>) -> Option<(f64, f64)> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let scale = monitor.scale_factor();
    let x = monitor.position().x as f64 / scale;
    let y = monitor.position().y as f64 / scale;
    let w = monitor.size().width as f64 / scale;
    let h = monitor.size().height as f64 / scale;
    Some((x + (w - WIDTH) / 2.0, y + h - HEIGHT - BOTTOM_OFFSET))
}

fn present<R: Runtime>(app: &AppHandle<R>, state: &str, text: Option<&str>) -> u64 {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(window) = app.get_webview_window(LABEL) else {
        return generation;
    };
    if let Some((x, y)) = position(app) {
        let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition { x, y }));
    }
    let script = format!(
        "window.__diktatOverlay && window.__diktatOverlay.set({}, {});",
        serde_json::to_string(state).unwrap_or_else(|_| "\"\"".into()),
        serde_json::to_string(&text).unwrap_or_else(|_| "null".into()),
    );
    let _ = window.eval(&script);
    let _ = window.show();
    #[cfg(target_os = "linux")]
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_always_on_top(true);
    generation
}

pub fn show<R: Runtime>(app: &AppHandle<R>, state: OverlayState) {
    let label = match state {
        OverlayState::Recording => crate::i18n::tr("Aufnahme…"),
        OverlayState::Transcribing => crate::i18n::tr("Wird erkannt…"),
        OverlayState::Improving => crate::i18n::tr("Wird verbessert…"),
    };
    present(app, state.key(), Some(&label));
}

/// Show a short message in the pill and hide it again after a few seconds.
pub fn notice<R: Runtime>(app: &AppHandle<R>, text: &str) {
    let generation = present(app, "notice", Some(text));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(NOTICE_MS));
        if GENERATION.load(Ordering::SeqCst) == generation {
            hide(&app);
        }
    });
}

pub fn hide<R: Runtime>(app: &AppHandle<R>) {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.eval("window.__diktatOverlay && window.__diktatOverlay.set('hidden', null);");
        let _ = window.hide();
    }
}
