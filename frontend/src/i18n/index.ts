/**
 * Interface language: German (source texts), English, French.
 *
 * Texts are written in German in the code and wrapped in `t('…')`. The
 * translations live in `messages.json` (shared with the native side, see
 * `src-tauri/src/i18n.rs`). Placeholders are `{0}`, `{1}`, …
 *
 * Changing the language reloads the window, so every text (also those computed
 * once at module level) is shown in the new language.
 */
import messages from './messages.json';

export type Lang = 'de' | 'en' | 'fr';
export const LANGUAGES: { code: Lang; label: string }[] = [
  { code: 'fr', label: 'Français' },
  { code: 'en', label: 'English' },
  { code: 'de', label: 'Deutsch' },
];

const STORAGE_KEY = 'ui-language';
type Entry = { en?: string; fr?: string };
const dict = messages as Record<string, Entry>;

function detect(): Lang {
  if (typeof window === 'undefined') {
    // Outside the app window (static export, unit tests): DIKTINO_UI_LANG or English.
    const env = typeof process !== 'undefined' ? process.env?.DIKTINO_UI_LANG : undefined;
    return env === 'de' || env === 'fr' ? env : 'en';
  }
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (saved === 'de' || saved === 'en' || saved === 'fr') return saved;
  } catch {
    /* storage unavailable */
  }
  const nav = (typeof navigator !== 'undefined' && (navigator.languages?.[0] || navigator.language)) || 'en';
  const code = nav.slice(0, 2).toLowerCase();
  return code === 'de' || code === 'fr' ? code : 'en';
}

let current: Lang = detect();

export function getLang(): Lang {
  return current;
}

/** Language code for `<html lang>` and date formatting. */
export function getLocale(): string {
  return current === 'de' ? 'de-DE' : current === 'fr' ? 'fr-FR' : 'en-GB';
}

function fill(text: string, args: unknown[]): string {
  return args.length ? text.replace(/\{(\d+)\}/g, (m, i) => (Number(i) < args.length ? String(args[Number(i)]) : m)) : text;
}

/** Translate a key combination label such as `Strg+Umschalt+Leertaste`, key by key. */
export function tKeys(label: string): string {
  return label
    .split('+')
    .map((part) => t(part.trim()))
    .join('+');
}

/** Translate a German source text into the interface language. */
export function t(german: string, ...args: unknown[]): string {
  if (current === 'de') return fill(german, args);
  const entry = dict[german];
  const translated = entry && (current === 'fr' ? entry.fr : entry.en);
  return fill(translated || german, args);
}

/**
 * Translate a message that may come from the native side (errors are written
 * in German there and usually already translated, but some are not).
 */
export function tMsg(message: unknown): string {
  const text = message instanceof Error ? message.message : String(message ?? '');
  return t(text);
}

/** Speaker labels are stored as "Sprecher 1", "Sprecher 2", … */
export function tSpeaker(label: string | null | undefined): string {
  if (!label) return '';
  const m = /^Sprecher (\d+)$/.exec(label);
  return m ? t('Sprecher {0}', m[1]) : label;
}

/** Tell the native side (tray, notifications, dictation messages). */
export async function syncNativeLanguage(): Promise<void> {
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('app_set_ui_language', { language: current });
  } catch {
    /* not running in Tauri */
  }
}

export async function setLang(lang: Lang): Promise<void> {
  if (lang === current) return;
  try {
    window.localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    /* ignore */
  }
  current = lang;
  await syncNativeLanguage();
  window.location.reload();
}

/** Name of a language (ISO code) in the interface language, e.g. "fr" → "Français". */
export function languageName(code: string, fallback?: string): string {
  if (code === 'auto') return t('Automatisch erkennen');
  try {
    const tag = code === 'zh-tw' ? 'zh-Hant' : code;
    const name = new Intl.DisplayNames([current], { type: 'language' }).of(tag);
    if (name && name !== tag) return name.charAt(0).toLocaleUpperCase(getLocale()) + name.slice(1);
  } catch {
    /* Intl.DisplayNames unavailable */
  }
  return fallback ? t(fallback) : code;
}
