//! Hotkey parsing for the dictation shortcut.
//!
//! Users may type the shortcut in German ("Strg+Umschalt+Leertaste") or in the
//! accelerator syntax understood by `tauri-plugin-global-shortcut`
//! ("ctrl+shift+space"). Both are normalised to one canonical accelerator
//! string plus a German display label. Validation rules (at least one main key,
//! no `fn` key) are adapted from Handy (https://github.com/cjpais/Handy, MIT,
//! `shortcut/tauri_impl.rs::validate_shortcut`).

use serde::Serialize;

pub const DEFAULT_HOTKEY: &str = "Ctrl+Shift+Space";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

impl Modifier {
    fn accelerator(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::Shift => "Shift",
            Modifier::Super => "Super",
        }
    }

    fn german(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Strg",
            Modifier::Alt => "Alt",
            Modifier::Shift => "Umschalt",
            Modifier::Super => "Windows",
        }
    }

    fn parse(token: &str) -> Option<Self> {
        match token {
            "ctrl" | "control" | "strg" | "steuerung" => Some(Modifier::Ctrl),
            "alt" | "option" => Some(Modifier::Alt),
            "shift" | "umschalt" | "umsch" | "hochstell" | "maj" => Some(Modifier::Shift),
            "super" | "win" | "windows" | "meta" | "cmd" | "command" => Some(Modifier::Super),
            _ => None,
        }
    }
}

/// A validated hotkey.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hotkey {
    /// Canonical accelerator, e.g. `Ctrl+Shift+Space`.
    pub accelerator: String,
    /// German label for the UI, e.g. `Strg+Umschalt+Leertaste`.
    pub label: String,
    /// True when Shift is part of the combination (released before pasting).
    pub uses_shift: bool,
}

/// Returns (accelerator key name, German label) for a main key token.
fn parse_main_key(token: &str) -> Option<(String, String)> {
    let named: Option<(&str, &str)> = match token {
        "space" | "leertaste" | "leer" | "espace" => Some(("Space", "Leertaste")),
        "enter" | "return" | "eingabe" | "eingabetaste" | "entrée" => Some(("Enter", "Eingabe")),
        "tab" | "tabulator" => Some(("Tab", "Tab")),
        "esc" | "escape" | "échap" => Some(("Escape", "Esc")),
        "insert" | "einfg" | "einfügen" => Some(("Insert", "Einfg")),
        "delete" | "entf" | "entfernen" | "suppr" => Some(("Delete", "Entf")),
        "home" | "pos1" | "début" => Some(("Home", "Pos1")),
        "end" | "ende" | "fin" => Some(("End", "Ende")),
        "pageup" | "bildauf" => Some(("PageUp", "Bild auf")),
        "pagedown" | "bildab" => Some(("PageDown", "Bild ab")),
        "up" | "arrowup" | "pfeilhoch" => Some(("ArrowUp", "Pfeil hoch")),
        "down" | "arrowdown" | "pfeilrunter" => Some(("ArrowDown", "Pfeil runter")),
        "left" | "arrowleft" | "pfeillinks" => Some(("ArrowLeft", "Pfeil links")),
        "right" | "arrowright" | "pfeilrechts" => Some(("ArrowRight", "Pfeil rechts")),
        "pause" => Some(("Pause", "Pause")),
        "scrolllock" | "rollen" | "arrêtdéfil" => Some(("ScrollLock", "Rollen")),
        _ => None,
    };
    if let Some((acc, label)) = named {
        return Some((acc.to_string(), label.to_string()));
    }

    // F1..F12
    if let Some(num) = token.strip_prefix('f') {
        if let Ok(n) = num.parse::<u8>() {
            if (1..=12).contains(&n) {
                let k = format!("F{}", n);
                return Some((k.clone(), k));
            }
        }
    }

    // Single letter or digit, also DOM-style codes such as `KeyA` / `Digit1`.
    let simple = token
        .strip_prefix("key")
        .filter(|s| s.chars().count() == 1)
        .or_else(|| token.strip_prefix("digit").filter(|s| s.chars().count() == 1))
        .unwrap_or(token);
    let mut chars = simple.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            let k = c.to_ascii_uppercase().to_string();
            return Some((k.clone(), k));
        }
    }
    None
}

fn is_function_key(acc: &str) -> bool {
    acc.len() >= 2 && acc.starts_with('F') && acc[1..].chars().all(|c| c.is_ascii_digit())
}

/// Parse and validate a hotkey string. Errors are user-facing German messages.
pub fn parse_hotkey(raw: &str) -> Result<Hotkey, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(crate::i18n::tr("Bitte legen Sie eine Tastenkombination fest."));
    }

    let mut modifiers: Vec<Modifier> = Vec::new();
    let mut main_key: Option<(String, String)> = None;

    for part in trimmed.split('+') {
        // "Bild auf" / "Pfeil hoch" are written with spaces in the label.
        let token: String = part
            .trim()
            .to_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if token.is_empty() {
            return Err(crate::i18n::tr("Die Tastenkombination ist unvollständig."));
        }
        if token == "fn" || token == "function" {
            return Err(crate::i18n::tr("Die Fn-Taste kann nicht verwendet werden."));
        }
        if let Some(m) = Modifier::parse(&token) {
            if main_key.is_some() {
                return Err(crate::i18n::tr("Zusatztasten (Strg, Alt, Umschalt) müssen vor der Haupttaste stehen."));
            }
            if !modifiers.contains(&m) {
                modifiers.push(m);
            }
            continue;
        }
        match parse_main_key(&token) {
            Some(key) => {
                if main_key.is_some() {
                    return Err(crate::i18n::tr("Bitte nur eine Haupttaste verwenden."));
                }
                main_key = Some(key);
            }
            None => {
                return Err(crate::i18n::trf("Die Taste „{0}“ wird nicht unterstützt.", &[&part.trim()]));
            }
        }
    }

    let (key_acc, key_label) = main_key.ok_or_else(|| {
        crate::i18n::tr("Bitte ergänzen Sie eine Haupttaste (z. B. Leertaste oder einen Buchstaben).")
    })?;

    // Without a modifier the key could not be typed normally any more
    // (except function keys, Pause and Scroll Lock, which are not needed for text).
    if modifiers.is_empty() && !is_function_key(&key_acc) && !matches!(key_acc.as_str(), "Pause" | "ScrollLock") {
        return Err(crate::i18n::tr("Bitte kombinieren Sie die Taste mit Strg, Alt oder Umschalt."));
    }
    // Shift + letter alone would block typing capital letters.
    if modifiers == [Modifier::Shift] && key_acc.len() == 1 {
        return Err(crate::i18n::tr("Umschalt plus Buchstabe wird zum Schreiben gebraucht. Bitte zusätzlich Strg oder Alt verwenden."));
    }

    modifiers.sort();
    let mut acc_parts: Vec<String> = modifiers.iter().map(|m| m.accelerator().to_string()).collect();
    let mut label_parts: Vec<String> = modifiers.iter().map(|m| m.german().to_string()).collect();
    acc_parts.push(key_acc);
    label_parts.push(key_label);

    Ok(Hotkey {
        accelerator: acc_parts.join("+"),
        label: label_parts.join("+"),
        uses_shift: modifiers.contains(&Modifier::Shift),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkey_is_valid_and_labelled_in_german() {
        let hk = parse_hotkey(DEFAULT_HOTKEY).unwrap();
        assert_eq!(hk.accelerator, "Ctrl+Shift+Space");
        assert_eq!(hk.label, "Strg+Umschalt+Leertaste");
        assert!(hk.uses_shift);
    }

    #[test]
    fn german_input_is_normalised() {
        let hk = parse_hotkey("Strg + Umschalt + Leertaste").unwrap();
        assert_eq!(hk.accelerator, "Ctrl+Shift+Space");
        let hk = parse_hotkey("umschalt+strg+leertaste").unwrap();
        assert_eq!(hk.accelerator, "Ctrl+Shift+Space");
    }

    #[test]
    fn modifier_order_is_canonical_and_duplicates_collapse() {
        let hk = parse_hotkey("shift+alt+ctrl+ctrl+d").unwrap();
        assert_eq!(hk.accelerator, "Ctrl+Alt+Shift+D");
        assert_eq!(hk.label, "Strg+Alt+Umschalt+D");
    }

    #[test]
    fn dom_codes_and_function_keys() {
        assert_eq!(parse_hotkey("Ctrl+KeyD").unwrap().accelerator, "Ctrl+D");
        assert_eq!(parse_hotkey("Alt+Digit1").unwrap().accelerator, "Alt+1");
        assert_eq!(parse_hotkey("F9").unwrap().accelerator, "F9");
        assert_eq!(parse_hotkey("Ctrl+Bild auf").unwrap().accelerator, "Ctrl+PageUp");
        assert!(!parse_hotkey("Alt+F2").unwrap().uses_shift);
    }

    #[test]
    fn ui_presets_are_valid() {
        // Keep in sync with HOTKEY_PRESETS in src/components/Dictation/types.ts.
        for raw in [
            "Ctrl+Shift+Space", "Ctrl+Alt+Space", "Ctrl+Alt+D", "Ctrl+Shift+D",
            "F8", "F9", "F10", "Pause", "ScrollLock",
        ] {
            let hk = parse_hotkey(raw).unwrap_or_else(|e| panic!("{raw}: {e}"));
            assert_eq!(hk.accelerator, raw);
        }
    }

    #[test]
    fn rejects_invalid_combinations() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("ctrl+shift").is_err()); // no main key
        assert!(parse_hotkey("space").is_err()); // no modifier
        assert!(parse_hotkey("a").is_err());
        assert!(parse_hotkey("shift+a").is_err()); // blocks capital letters
        assert!(parse_hotkey("ctrl+a+b").is_err()); // two main keys
        assert!(parse_hotkey("ctrl+space+shift").is_err()); // wrong order
        assert!(parse_hotkey("fn+space").is_err());
        assert!(parse_hotkey("ctrl++space").is_err());
        assert!(parse_hotkey("ctrl+ö").is_err());
        assert!(parse_hotkey("F13").is_err());
    }

    #[test]
    fn canonical_accelerator_is_accepted_by_global_shortcut_parser() {
        use tauri_plugin_global_shortcut::Shortcut;
        for raw in [
            DEFAULT_HOTKEY,
            "Strg+Alt+D",
            "F9",
            "Ctrl+Bild ab",
            "Alt+Pfeil hoch",
            "Ctrl+Shift+Eingabe",
            "Super+Shift+Entf",
            "Pause",
            "Rollen",
            "Ctrl+Alt+Leertaste",
        ] {
            let hk = parse_hotkey(raw).unwrap();
            assert!(
                hk.accelerator.parse::<Shortcut>().is_ok(),
                "{} -> {} should parse",
                raw,
                hk.accelerator
            );
        }
    }
}
