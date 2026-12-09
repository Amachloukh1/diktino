//! Interface language (German, English, French) for texts produced by the
//! native side: tray menu, dictation overlay, notifications and error messages.
//!
//! The source texts are German. Translations come from the same dictionary as
//! the web UI (`frontend/src/i18n/messages.json`), so every text is translated
//! in exactly one place. Unknown texts are shown in German.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};
use tauri::{AppHandle, Manager, Runtime};

pub const SUPPORTED: &[&str] = &["de", "en", "fr"];
const LANGUAGE_FILE: &str = "ui-language";

#[derive(Deserialize)]
struct Entry {
    en: Option<String>,
    fr: Option<String>,
}

fn dictionary() -> &'static HashMap<String, Entry> {
    static DICT: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    DICT.get_or_init(|| {
        serde_json::from_str(include_str!("../../src/i18n/messages.json")).unwrap_or_else(|e| {
            log::error!("i18n: invalid messages.json: {}", e);
            HashMap::new()
        })
    })
}

fn current_cell() -> &'static RwLock<String> {
    static LANG: OnceLock<RwLock<String>> = OnceLock::new();
    LANG.get_or_init(|| RwLock::new(default_language()))
}

/// Language of the operating system, if it is one we support; English otherwise.
pub fn default_language() -> String {
    let locale = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    let code = locale.split(['-', '_']).next().unwrap_or("");
    if SUPPORTED.contains(&code) {
        code.to_string()
    } else {
        "en".to_string()
    }
}

pub fn normalize(lang: &str) -> Option<String> {
    let code = lang.trim().to_lowercase();
    let code = code.split(['-', '_']).next().unwrap_or("");
    SUPPORTED.contains(&code).then(|| code.to_string())
}

pub fn current() -> String {
    current_cell().read().map(|l| l.clone()).unwrap_or_else(|_| "en".into())
}

pub fn set_current(lang: &str) {
    if let Some(lang) = normalize(lang) {
        if let Ok(mut l) = current_cell().write() {
            *l = lang;
        }
    }
}

/// Translate a German source text into the current interface language.
pub fn tr(german: &str) -> String {
    translate(german, &current())
}

/// Like [`tr`], then replaces `{0}`, `{1}`, … with `args`.
pub fn trf(german: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut text = tr(german);
    for (i, arg) in args.iter().enumerate() {
        text = text.replace(&format!("{{{}}}", i), &arg.to_string());
    }
    text
}

pub fn translate(german: &str, lang: &str) -> String {
    if lang == "de" {
        return german.to_string();
    }
    dictionary()
        .get(german)
        .and_then(|e| if lang == "fr" { e.fr.clone() } else { e.en.clone() })
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| german.to_string())
}

/// Load the saved interface language (or the system language) at start-up.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let saved = app
        .path()
        .app_config_dir()
        .ok()
        .and_then(|d| std::fs::read_to_string(d.join(LANGUAGE_FILE)).ok())
        .and_then(|s| normalize(&s));
    set_current(&saved.unwrap_or_else(default_language));
    log::info!("i18n: interface language {}", current());
}

/// Called by the web UI when the user picks a language (and once at start-up).
#[tauri::command]
pub fn app_set_ui_language<R: Runtime>(app: AppHandle<R>, language: String) -> Result<String, String> {
    let lang = normalize(&language).ok_or_else(|| "unsupported language".to_string())?;
    let changed = lang != current();
    set_current(&lang);
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Err(e) = std::fs::write(dir.join(LANGUAGE_FILE), &lang) {
            log::warn!("i18n: could not save language: {}", e);
        }
    }
    if changed {
        crate::tray::update_tray_menu(&app);
    }
    Ok(lang)
}

#[tauri::command]
pub fn app_get_ui_language() -> String {
    current()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_parses_and_translates() {
        assert!(!dictionary().is_empty());
        assert_eq!(translate("Einstellungen", "de"), "Einstellungen");
        assert_eq!(translate("Einstellungen", "en"), "Settings");
        assert_eq!(translate("Einstellungen", "fr"), "Paramètres");
        assert_eq!(translate("unbekannter Text xyz", "fr"), "unbekannter Text xyz");
    }

    #[test]
    fn normalizes_locales() {
        assert_eq!(normalize("fr-FR").as_deref(), Some("fr"));
        assert_eq!(normalize("de_AT").as_deref(), Some("de"));
        assert_eq!(normalize("es"), None);
    }
}
