//! Dictation settings, persisted with the app's tauri-plugin-store
//! (file `dictation.json`, key `settings`), like the recording preferences.

use super::hotkey::DEFAULT_HOTKEY;
use super::state::ActivationMode;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

const STORE_FILE: &str = "dictation.json";
const STORE_KEY: &str = "settings";

/// How "Mit KI verbessern" treats the speaker's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ImproveStyle {
    /// Only punctuation, capitalisation and filler words; dialect stays (default).
    #[default]
    Woertlich,
    /// Standard German; dialect only when the meaning is unambiguous.
    Hochdeutsch,
}

impl ImproveStyle {
    /// Value of the gateway's `mode` field for `verbessern`.
    pub fn as_str(self) -> &'static str {
        match self {
            ImproveStyle::Woertlich => "woertlich",
            ImproveStyle::Hochdeutsch => "hochdeutsch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DictationSettings {
    /// Canonical accelerator, e.g. `Ctrl+Shift+Space`.
    pub hotkey: String,
    pub mode: ActivationMode,
    /// "Mit KI verbessern" via the configured AI provider (off by default).
    pub improve_with_ai: bool,
    /// "Wörtlich" (default) or "Hochdeutsch" for "Mit KI verbessern".
    pub improve_style: ImproveStyle,
    /// "Nur in Zwischenablage kopieren" instead of pasting.
    pub clipboard_only: bool,
}

impl Default for DictationSettings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.to_string(),
            mode: ActivationMode::Hold,
            improve_with_ai: false,
            improve_style: ImproveStyle::Woertlich,
            clipboard_only: false,
        }
    }
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> DictationSettings {
    let store = match app.store(STORE_FILE) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("dictation: settings store unavailable: {}", e);
            return DictationSettings::default();
        }
    };
    store
        .get(STORE_KEY)
        .and_then(|v| serde_json::from_value::<DictationSettings>(v).ok())
        .unwrap_or_default()
}

pub fn save<R: Runtime>(app: &AppHandle<R>, settings: &DictationSettings) -> Result<(), String> {
    let store = app
        .store(STORE_FILE)
        .map_err(|e| crate::i18n::trf("Einstellungen konnten nicht gespeichert werden: {0}", &[&e]))?;
    let value = serde_json::to_value(settings).map_err(|e| e.to_string())?;
    store.set(STORE_KEY, value);
    store
        .save()
        .map_err(|e| crate::i18n::trf("Einstellungen konnten nicht gespeichert werden: {0}", &[&e]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let s = DictationSettings::default();
        assert_eq!(s.hotkey, "Ctrl+Shift+Space");
        assert_eq!(s.mode, ActivationMode::Hold);
        assert!(!s.improve_with_ai);
        assert!(!s.clipboard_only);
        assert_eq!(s.improve_style, ImproveStyle::Woertlich);
    }

    #[test]
    fn improve_style_serializes_for_gateway() {
        let s: DictationSettings =
            serde_json::from_value(serde_json::json!({"improveStyle": "hochdeutsch"})).unwrap();
        assert_eq!(s.improve_style, ImproveStyle::Hochdeutsch);
        assert_eq!(s.improve_style.as_str(), "hochdeutsch");
        let json = serde_json::to_value(DictationSettings::default()).unwrap();
        assert_eq!(json["improveStyle"], "woertlich");
    }

    #[test]
    fn partial_json_falls_back_to_defaults() {
        let s: DictationSettings =
            serde_json::from_value(serde_json::json!({"mode": "toggle"})).unwrap();
        assert_eq!(s.mode, ActivationMode::Toggle);
        assert_eq!(s.hotkey, "Ctrl+Shift+Space");
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["improveWithAi"], false);
        assert_eq!(json["clipboardOnly"], false);
    }
}
