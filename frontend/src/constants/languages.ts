import { languageName, t } from '@/i18n';
// ISO 639-1 language codes supported by Whisper
const RAW_LANGUAGES = [
  { code: 'de', name: 'Deutsch' },
  { code: 'auto', name: t("Automatisch erkennen") },
  { code: 'en', name: 'Englisch' },
  { code: 'zh', name: 'Chinesisch' },
  { code: 'es', name: 'Spanisch' },
  { code: 'ru', name: 'Russisch' },
  { code: 'ko', name: 'Koreanisch' },
  { code: 'fr', name: t("Französisch") },
  { code: 'ja', name: 'Japanisch' },
  { code: 'pt', name: 'Portugiesisch' },
  { code: 'tr', name: t("Türkisch") },
  { code: 'pl', name: 'Polnisch' },
  { code: 'ca', name: 'Katalanisch' },
  { code: 'nl', name: t("Niederländisch") },
  { code: 'ar', name: 'Arabisch' },
  { code: 'sv', name: 'Schwedisch' },
  { code: 'it', name: 'Italienisch' },
  { code: 'id', name: 'Indonesisch' },
  { code: 'hi', name: 'Hindi' },
  { code: 'fi', name: 'Finnisch' },
  { code: 'vi', name: 'Vietnamesisch' },
  { code: 'he', name: t("Hebräisch") },
  { code: 'uk', name: 'Ukrainisch' },
  { code: 'el', name: 'Griechisch' },
  { code: 'ms', name: 'Malaiisch' },
  { code: 'cs', name: 'Tschechisch' },
  { code: 'ro', name: t("Rumänisch") },
  { code: 'da', name: t("Dänisch") },
  { code: 'hu', name: 'Ungarisch' },
  { code: 'ta', name: 'Tamil' },
  { code: 'no', name: 'Norwegisch' },
  { code: 'th', name: t("Thailändisch") },
  { code: 'ur', name: 'Urdu' },
  { code: 'hr', name: 'Kroatisch' },
  { code: 'bg', name: 'Bulgarisch' },
  { code: 'lt', name: 'Litauisch' },
];

/** Names shown in the interface language. */
export const LANGUAGES = RAW_LANGUAGES.map((l) => ({ ...l, name: languageName(l.code, l.name) }));

