import { languageName, t } from '@/i18n';
export interface LanguageOption {
  code: string;
  label: string;
}

/**
 * Language options offered in the summary language pickers.
 * Codes must stay in sync with `language_name_from_code` in
 * `frontend/src-tauri/src/summary/processor.rs`.
 */
const RAW_LANGUAGE_OPTIONS: LanguageOption[] = [
  { code: 'en', label: 'Englisch' },
  { code: 'zh', label: 'Chinesisch' },
  { code: 'zh-tw', label: 'Chinesisch (traditionell)' },
  { code: 'de', label: 'Deutsch' },
  { code: 'es', label: 'Spanisch' },
  { code: 'ru', label: 'Russisch' },
  { code: 'ko', label: 'Koreanisch' },
  { code: 'fr', label: t("Französisch") },
  { code: 'ja', label: 'Japanisch' },
  { code: 'pt', label: 'Portugiesisch' },
  { code: 'it', label: 'Italienisch' },
  { code: 'nl', label: t("Niederländisch") },
  { code: 'pl', label: 'Polnisch' },
  { code: 'ar', label: 'Arabisch' },
  { code: 'hi', label: 'Hindi' },
  { code: 'ta', label: 'Tamil' },
  { code: 'tr', label: t("Türkisch") },
  { code: 'vi', label: 'Vietnamesisch' },
  { code: 'th', label: t("Thailändisch") },
  { code: 'id', label: 'Indonesisch' },
  { code: 'sv', label: 'Schwedisch' },
  { code: 'cs', label: 'Tschechisch' },
  { code: 'da', label: t("Dänisch") },
  { code: 'fi', label: 'Finnisch' },
  { code: 'el', label: 'Griechisch' },
  { code: 'he', label: t("Hebräisch") },
  { code: 'hu', label: 'Ungarisch' },
  { code: 'no', label: 'Norwegisch' },
  { code: 'ro', label: t("Rumänisch") },
  { code: 'uk', label: 'Ukrainisch' },
];

/** Names shown in the interface language. */
export const LANGUAGE_OPTIONS: LanguageOption[] = RAW_LANGUAGE_OPTIONS.map((l) => ({ ...l, label: languageName(l.code, l.label) }));


export const AUTO_VALUE = '__auto__' as const;

const SUPPORTED_CODES: ReadonlySet<string> = new Set(LANGUAGE_OPTIONS.map((o) => o.code));

/**
 * Normalises a raw locale string (from transcription or storage) into a code we
 * can translate into. Handles BCP-47 regional tags: `pt-BR` -> `pt`, `en_GB` -> `en`.
 * Returns null for unsupported languages so callers can fall back to English
 * rather than sending a code Rust will silently drop.
 */
export function normaliseLanguageCode(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const lower = raw.toLowerCase().replace(/_/g, '-');
  if (SUPPORTED_CODES.has(lower)) return lower;
  const base = lower.split('-')[0];
  if (SUPPORTED_CODES.has(base)) return base;
  return null;
}

export function labelForCode(code: string): string {
  return LANGUAGE_OPTIONS.find((l) => l.code === code)?.label ?? code;
}
