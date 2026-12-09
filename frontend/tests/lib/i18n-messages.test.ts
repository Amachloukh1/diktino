import { describe, expect, test } from 'bun:test';
import messages from '../../src/i18n/messages.json';

const placeholders = (s: string) => (s.match(/\{\d+\}/g) ?? []).sort().join(',');

describe('interface translations', () => {
  const entries = Object.entries(messages as Record<string, { en?: string; fr?: string }>);

  test('every German text has an English and a French translation', () => {
    const missing = entries.filter(([, v]) => !v.en || !v.fr).map(([k]) => k);
    expect(missing).toEqual([]);
  });

  test('translations keep the same placeholders', () => {
    const wrong = entries
      .filter(([k, v]) => placeholders(k) !== placeholders(v.en ?? '') || placeholders(k) !== placeholders(v.fr ?? ''))
      .map(([k]) => k);
    expect(wrong).toEqual([]);
  });
});
