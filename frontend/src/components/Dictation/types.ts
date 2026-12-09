import { t } from '@/i18n';
// Types and helpers for the system-wide dictation (see src-tauri/src/dictation).

export type DictationPhase = 'idle' | 'recording' | 'processing';
export type ActivationMode = 'hold' | 'toggle';
/** "Mit KI verbessern": keep the speaker's words, or write standard German. */
export type ImproveStyle = 'woertlich' | 'hochdeutsch';

export interface DictationSettings {
  hotkey: string;
  mode: ActivationMode;
  improveWithAi: boolean;
  improveStyle: ImproveStyle;
  clipboardOnly: boolean;
}

export interface DictationStatus {
  phase: DictationPhase;
  settings: DictationSettings;
  hotkeyLabel: string;
  hotkeyActive: boolean;
  hotkeyError: string | null;
}

export interface DictationHistoryEntry {
  id: number;
  text: string;
  createdAt: string;
  improved: boolean;
  delivery: 'pasted' | 'clipboard' | 'none';
}

export interface DictationNotice {
  kind: 'info' | 'error' | 'offline';
  message: string;
}

export const DICTATION_EVENTS = {
  state: 'dictation-state',
  result: 'dictation-result',
  notice: 'dictation-notice',
} as const;

const MODIFIER_CODES = new Set([
  'ControlLeft', 'ControlRight', 'ShiftLeft', 'ShiftRight',
  'AltLeft', 'AltRight', 'MetaLeft', 'MetaRight', 'OSLeft', 'OSRight',
]);

const NAMED_CODES: Record<string, string> = {
  Space: 'Space',
  Enter: 'Enter',
  NumpadEnter: 'Enter',
  Tab: 'Tab',
  Escape: 'Escape',
  Insert: 'Insert',
  Delete: 'Delete',
  Home: 'Home',
  End: 'End',
  PageUp: 'PageUp',
  PageDown: 'PageDown',
  ArrowUp: 'ArrowUp',
  ArrowDown: 'ArrowDown',
  ArrowLeft: 'ArrowLeft',
  ArrowRight: 'ArrowRight',
  Pause: t("Pause"),
  ScrollLock: 'ScrollLock',
};

/**
 * Turn a keydown event into an accelerator string such as "Ctrl+Shift+Space".
 * Returns null while only modifiers are held or for unsupported keys.
 * The Rust side validates and normalises the result (dictation_check_hotkey).
 */
export function hotkeyFromKeyboardEvent(e: KeyboardEvent): string | null {
  if (MODIFIER_CODES.has(e.code)) return null;
  let key: string | undefined = NAMED_CODES[e.code];
  if (!key) {
    const letter = /^Key([A-Z])$/.exec(e.code);
    const digit = /^Digit([0-9])$/.exec(e.code);
    const fkey = /^F([1-9]|1[0-2])$/.exec(e.code);
    key = letter?.[1] ?? digit?.[1] ?? (fkey ? `F${fkey[1]}` : undefined);
  }
  if (!key) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  if (e.metaKey) parts.push('Super');
  parts.push(key);
  return parts.join('+');
}

/** Ready-made combinations offered in a list (no key capture needed). */
export const HOTKEY_PRESETS: Array<{ value: string; label: string }> = [
  { value: 'Ctrl+Shift+Space', label: t('Strg+Umschalt+Leertaste (Standard)') },
  { value: 'Ctrl+Alt+Space', label: t('Strg+Alt+Leertaste') },
  { value: 'Ctrl+Alt+D', label: t('Strg+Alt+D') },
  { value: 'Ctrl+Shift+D', label: t('Strg+Umschalt+D') },
  { value: 'F8', label: 'F8' },
  { value: 'F9', label: 'F9' },
  { value: 'F10', label: 'F10' },
  { value: 'Pause', label: t('Pause') },
  { value: 'ScrollLock', label: t('Rollen') },
];

/** Label (in the interface language) of the modifiers currently held, for live feedback while capturing. */
export function heldModifiersLabel(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push(t('Strg'));
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push(t('Umschalt'));
  if (e.metaKey) parts.push('Win');
  return parts.join('+');
}
