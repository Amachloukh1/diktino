import { describe, expect, test } from 'bun:test';
import {
  displayedDictationLanguage,
  pickWhisperModel,
  migrateSlowWhisperConfig,
  WHISPER_DICTATION_MODEL,
} from '../../src/lib/diktat/dictation-language';

describe('displayedDictationLanguage', () => {
  test('Parakeet always shows Automatisch, whatever language is stored', () => {
    expect(displayedDictationLanguage('parakeet', 'de')).toBe('auto');
    expect(displayedDictationLanguage('parakeet', 'fr')).toBe('auto');
  });

  test('Whisper shows the stored language', () => {
    expect(displayedDictationLanguage('localWhisper', 'fr')).toBe('fr');
    expect(displayedDictationLanguage('localWhisper', '')).toBe('auto');
    expect(displayedDictationLanguage('localWhisper', 'auto-translate')).toBe('auto');
  });
});

describe('pickWhisperModel', () => {
  const m = (name: string, status: unknown = 'Available') => ({ name, status });

  test('uses the fast dictation model when it is downloaded', () => {
    expect(pickWhisperModel([m('large-v3-turbo-q5_0'), m(WHISPER_DICTATION_MODEL)])).toBe(WHISPER_DICTATION_MODEL);
  });

  test('does not fall back to slow large models', () => {
    expect(pickWhisperModel([m('large-v3-turbo-q5_0'), m('large-v3')])).toBeNull();
  });

  test('a missing or broken dictation model means download', () => {
    expect(pickWhisperModel([m(WHISPER_DICTATION_MODEL, 'Missing')])).toBeNull();
    expect(pickWhisperModel([m(WHISPER_DICTATION_MODEL, { Error: 'x' })])).toBeNull();
  });

  test('the dictation model is small enough for office PCs', () => {
    expect(WHISPER_DICTATION_MODEL).toBe('small-q5_1');
  });
});

describe('migrateSlowWhisperConfig', () => {
  const m = (name: string, status: unknown = 'Available') => ({ name, status });

  test('leaves Parakeet and the fast Whisper model alone', () => {
    expect(migrateSlowWhisperConfig('parakeet', 'parakeet-tdt-0.6b-v3-int8', [])).toBeNull();
    expect(migrateSlowWhisperConfig('localWhisper', WHISPER_DICTATION_MODEL, [])).toBeNull();
  });

  test('moves a slow Whisper model to the fast one when it is downloaded', () => {
    expect(migrateSlowWhisperConfig('localWhisper', 'large-v3-turbo-q5_0', [m(WHISPER_DICTATION_MODEL)]))
      .toEqual({ provider: 'localWhisper', model: WHISPER_DICTATION_MODEL });
  });

  test('falls back to Parakeet when the fast model is missing', () => {
    expect(migrateSlowWhisperConfig('localWhisper', 'large-v3-turbo-q5_0', [m('large-v3-turbo-q5_0')]))
      .toEqual({ provider: 'parakeet', model: 'parakeet-tdt-0.6b-v3-int8' });
  });
});
