//! Insert dictated text into the focused application.
//!
//! Adapted from Handy (https://github.com/cjpais/Handy, MIT, `clipboard.rs` /
//! `input.rs`): save the current clipboard, put the text on the clipboard,
//! send Ctrl+V (Cmd+V on macOS) with enigo, wait, then restore the previous
//! clipboard (text or image), clearing it if it was empty.
//!
//! The sequencing lives in [`paste_with_restore`] and only talks to the
//! [`ClipboardAccess`], [`PasteKeys`] and [`Sleep`] traits so it can be tested
//! without a desktop session.

use std::sync::Mutex;

/// Delay between writing the clipboard and sending the keys (Handy: 60 ms).
pub const DELAY_BEFORE_PASTE_MS: u64 = 60;
/// Delay before restoring the old clipboard. Applications read the clipboard
/// asynchronously when they handle Ctrl+V; restoring too early pastes the old
/// content (Handy uses 500 ms on Linux for the same reason).
#[cfg(target_os = "linux")]
pub const DELAY_AFTER_PASTE_MS: u64 = 500;
#[cfg(not(target_os = "linux"))]
pub const DELAY_AFTER_PASTE_MS: u64 = 250;

pub trait ClipboardAccess {
    type Saved;
    /// Snapshot of the current clipboard; `None` when it is empty/unreadable.
    fn save(&mut self) -> Option<Self::Saved>;
    fn set_text(&mut self, text: &str) -> Result<(), String>;
    fn restore(&mut self, saved: Self::Saved) -> Result<(), String>;
    fn clear(&mut self) -> Result<(), String>;
}

pub trait PasteKeys {
    /// Release modifiers the user may still hold from the hotkey.
    fn release_held_modifiers(&mut self, shift: bool) -> Result<(), String>;
    /// Send the platform paste chord (Ctrl+V / Cmd+V).
    fn send_paste(&mut self) -> Result<(), String>;
}

pub trait Sleep {
    fn sleep_ms(&mut self, ms: u64);
}

pub struct ThreadSleep;
impl Sleep for ThreadSleep {
    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PasteTiming {
    pub before_ms: u64,
    pub after_ms: u64,
}

impl Default for PasteTiming {
    fn default() -> Self {
        Self {
            before_ms: DELAY_BEFORE_PASTE_MS,
            after_ms: DELAY_AFTER_PASTE_MS,
        }
    }
}

/// Paste `text` via the clipboard and restore the previous clipboard content,
/// even when sending the keys failed.
pub fn paste_with_restore<C: ClipboardAccess, K: PasteKeys, S: Sleep>(
    clipboard: &mut C,
    keys: &mut K,
    sleep: &mut S,
    text: &str,
    release_shift: bool,
    timing: PasteTiming,
) -> Result<(), String> {
    let saved = clipboard.save();
    clipboard.set_text(text)?;
    sleep.sleep_ms(timing.before_ms);

    let result = keys
        .release_held_modifiers(release_shift)
        .and_then(|_| keys.send_paste());

    sleep.sleep_ms(timing.after_ms);
    let restore = match saved {
        Some(s) => clipboard.restore(s),
        // Nothing was there before: do not leave the dictation behind.
        None => clipboard.clear(),
    };
    if let Err(e) = restore {
        log::warn!("dictation: could not restore clipboard: {}", e);
    }
    result
}

// ---------------------------------------------------------------------------
// Real implementations (arboard + enigo)
// ---------------------------------------------------------------------------

/// Long-lived clipboard handle. On Linux/X11 the clipboard content is served
/// by the owning process, so the handle must outlive a single paste.
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

pub enum SavedClipboard {
    Text(String),
    Image(arboard::ImageData<'static>),
}

pub struct SystemClipboard;

impl SystemClipboard {
    fn with<T>(&self, f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
        let mut guard = CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(
                arboard::Clipboard::new()
                    .map_err(|e| crate::i18n::trf("Zwischenablage nicht verfügbar: {0}", &[&e]))?,
            );
        }
        let cb = guard.as_mut().expect("clipboard initialised above");
        f(cb).map_err(|e| crate::i18n::trf("Zwischenablage: {0}", &[&e]))
    }
}

impl ClipboardAccess for SystemClipboard {
    type Saved = SavedClipboard;

    fn save(&mut self) -> Option<SavedClipboard> {
        if let Ok(text) = self.with(|c| c.get_text()) {
            if !text.is_empty() {
                return Some(SavedClipboard::Text(text));
            }
        }
        // Only probe for an image when there is no text (decoding is costly).
        self.with(|c| c.get_image()).ok().map(SavedClipboard::Image)
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        self.with(|c| c.set_text(text))
    }

    fn restore(&mut self, saved: SavedClipboard) -> Result<(), String> {
        match saved {
            SavedClipboard::Text(t) => self.with(|c| c.set_text(t)),
            SavedClipboard::Image(img) => self.with(|c| c.set_image(img)),
        }
    }

    fn clear(&mut self) -> Result<(), String> {
        self.with(|c| c.clear())
    }
}

/// Copy text to the clipboard and leave it there ("Nur in Zwischenablage kopieren").
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    SystemClipboard.set_text(text)
}

/// Sends keys with enigo. On macOS enigo must run on the main thread
/// (Handy: `clipboard::with_enigo`), so the calls hop there.
pub struct EnigoKeys<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
}

fn run_enigo(f: impl FnOnce(&mut enigo::Enigo) -> Result<(), String>) -> Result<(), String> {
    let mut enigo = enigo::Enigo::new(&enigo::Settings::default())
        .map_err(|e| crate::i18n::trf("Tastatureingabe nicht möglich: {0}", &[&e]))?;
    f(&mut enigo)
}

impl<R: tauri::Runtime> EnigoKeys<R> {
    fn exec(
        &self,
        f: impl FnOnce(&mut enigo::Enigo) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            self.app
                .run_on_main_thread(move || {
                    let _ = tx.send(run_enigo(f));
                })
                .map_err(|e| crate::i18n::trf("Tastatureingabe nicht möglich: {0}", &[&e]))?;
            rx.recv()
                .map_err(|_| "Tastatureingabe abgebrochen".to_string())?
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = &self.app;
            run_enigo(f)
        }
    }
}

impl<R: tauri::Runtime> PasteKeys for EnigoKeys<R> {
    fn release_held_modifiers(&mut self, shift: bool) -> Result<(), String> {
        if !shift {
            return Ok(());
        }
        // Only Shift is released synthetically: releasing Alt or the Windows
        // key on its own would open the menu bar / start menu.
        self.exec(|e| {
            use enigo::{Direction, Key, Keyboard};
            e.key(Key::Shift, Direction::Release)
                .map_err(|e| format!("Umschalttaste: {}", e))
        })
    }

    fn send_paste(&mut self) -> Result<(), String> {
        self.exec(|enigo| {
            use enigo::{Direction, Key, Keyboard};
            // Platform key definitions from Handy `input::send_paste_ctrl_v`.
            #[cfg(target_os = "macos")]
            let (modifier, v_key) = (Key::Meta, Key::Unicode('v'));
            #[cfg(target_os = "windows")]
            let (modifier, v_key) = (Key::Control, Key::Other(0x56)); // VK_V, layout independent
            #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
            let (modifier, v_key) = (Key::Control, Key::Unicode('v'));

            enigo
                .key(modifier, Direction::Press)
                .map_err(|e| format!("Strg-Taste: {}", e))?;
            let click = enigo
                .key(v_key, Direction::Click)
                .map_err(|e| format!("V-Taste: {}", e));
            std::thread::sleep(std::time::Duration::from_millis(100));
            let release = enigo
                .key(modifier, Direction::Release)
                .map_err(|e| format!("Strg-Taste: {}", e));
            click.and(release)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<String>>>;

    struct MockClipboard {
        log: Log,
        content: Option<String>,
        fail_set: bool,
    }

    impl ClipboardAccess for MockClipboard {
        type Saved = String;
        fn save(&mut self) -> Option<String> {
            self.log.borrow_mut().push("save".into());
            self.content.clone()
        }
        fn set_text(&mut self, text: &str) -> Result<(), String> {
            self.log.borrow_mut().push(format!("set:{}", text));
            if self.fail_set {
                return Err("busy".into());
            }
            self.content = Some(text.to_string());
            Ok(())
        }
        fn restore(&mut self, saved: String) -> Result<(), String> {
            self.log.borrow_mut().push(format!("restore:{}", saved));
            self.content = Some(saved);
            Ok(())
        }
        fn clear(&mut self) -> Result<(), String> {
            self.log.borrow_mut().push("clear".into());
            self.content = None;
            Ok(())
        }
    }

    struct MockKeys {
        log: Log,
        fail: bool,
    }

    impl PasteKeys for MockKeys {
        fn release_held_modifiers(&mut self, shift: bool) -> Result<(), String> {
            self.log.borrow_mut().push(format!("release_shift:{}", shift));
            Ok(())
        }
        fn send_paste(&mut self) -> Result<(), String> {
            self.log.borrow_mut().push("paste".into());
            if self.fail {
                Err("no input".into())
            } else {
                Ok(())
            }
        }
    }

    struct MockSleep(Log);
    impl Sleep for MockSleep {
        fn sleep_ms(&mut self, ms: u64) {
            self.0.borrow_mut().push(format!("sleep:{}", ms));
        }
    }

    fn setup(content: Option<&str>, fail_set: bool, fail_keys: bool) -> (Log, MockClipboard, MockKeys, MockSleep) {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        (
            log.clone(),
            MockClipboard { log: log.clone(), content: content.map(String::from), fail_set },
            MockKeys { log: log.clone(), fail: fail_keys },
            MockSleep(log),
        )
    }

    const T: PasteTiming = PasteTiming { before_ms: 60, after_ms: 250 };

    #[test]
    fn restores_previous_text_after_paste() {
        let (log, mut cb, mut keys, mut sl) = setup(Some("alt"), false, false);
        paste_with_restore(&mut cb, &mut keys, &mut sl, "Hallo Welt", true, T).unwrap();
        assert_eq!(
            *log.borrow(),
            vec![
                "save",
                "set:Hallo Welt",
                "sleep:60",
                "release_shift:true",
                "paste",
                "sleep:250",
                "restore:alt"
            ]
        );
        assert_eq!(cb.content.as_deref(), Some("alt"));
    }

    #[test]
    fn clears_clipboard_when_it_was_empty() {
        let (log, mut cb, mut keys, mut sl) = setup(None, false, false);
        paste_with_restore(&mut cb, &mut keys, &mut sl, "x", false, T).unwrap();
        assert_eq!(log.borrow().last().unwrap(), "clear");
        assert!(cb.content.is_none());
    }

    #[test]
    fn restores_even_when_keys_fail() {
        let (log, mut cb, mut keys, mut sl) = setup(Some("alt"), false, true);
        let err = paste_with_restore(&mut cb, &mut keys, &mut sl, "x", false, T);
        assert!(err.is_err());
        assert_eq!(log.borrow().last().unwrap(), "restore:alt");
    }

    #[test]
    fn does_not_paste_when_clipboard_write_fails() {
        let (log, mut cb, mut keys, mut sl) = setup(Some("alt"), true, false);
        assert!(paste_with_restore(&mut cb, &mut keys, &mut sl, "x", false, T).is_err());
        assert!(!log.borrow().iter().any(|l| l == "paste"));
        assert_eq!(cb.content.as_deref(), Some("alt"));
    }
}
