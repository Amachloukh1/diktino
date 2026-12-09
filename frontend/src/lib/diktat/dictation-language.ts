// Diktino: "Diktiersprache" setting.
//
// Parakeet V3 detects the language on its own for every phrase and cannot be
// told which language is spoken, so short phrases sometimes come out in
// English. "Automatisch" keeps Parakeet (fast). A fixed language switches the
// recognition to the local Whisper model, which honours the language setting.

export const PARAKEET_DEFAULT_MODEL = 'parakeet-tdt-0.6b-v3-int8';
// Measured on a 2-core Windows CI machine (clang-cl build): 3.5 s of speech in
// 3.4 s with small-q5_1, 19 s with large-v3-turbo-q5_0. Dictation needs the
// small model; larger ones are too slow on office PCs without a GPU.
export const WHISPER_DICTATION_MODEL = 'small-q5_1';
export const WHISPER_DICTATION_MODEL_SIZE_MB = 181;

export interface WhisperModelLike {
  name: string;
  status: unknown;
}

/** The value the Diktiersprache select shows for the saved configuration. */
export function displayedDictationLanguage(provider: string, selectedLanguage: string | null | undefined): string {
  if (provider === 'parakeet') return 'auto';
  if (!selectedLanguage || selectedLanguage === 'auto-translate') return 'auto';
  return selectedLanguage;
}

/**
 * The Whisper model to use for a fixed language: always the fast dictation
 * model, or null when it still has to be downloaded. Larger models that may
 * already be on the PC are deliberately not used (too slow without a GPU).
 */
export function pickWhisperModel(models: WhisperModelLike[]): string | null {
  return models.some(m => m.name === WHISPER_DICTATION_MODEL && m.status === 'Available')
    ? WHISPER_DICTATION_MODEL
    : null;
}

/**
 * Beta 12 migration: beta 9-11 used large Whisper models that never finish on
 * office PCs. A saved Whisper config with another model switches to the fast
 * dictation model if it is downloaded, otherwise back to Parakeet
 * (Automatisch). Returns null when nothing has to change.
 */
export function migrateSlowWhisperConfig(
  provider: string,
  model: string,
  models: WhisperModelLike[],
): { provider: 'parakeet' | 'localWhisper'; model: string } | null {
  if (provider !== 'localWhisper' || model === WHISPER_DICTATION_MODEL) return null;
  const fast = pickWhisperModel(models);
  return fast
    ? { provider: 'localWhisper', model: fast }
    : { provider: 'parakeet', model: PARAKEET_DEFAULT_MODEL };
}
