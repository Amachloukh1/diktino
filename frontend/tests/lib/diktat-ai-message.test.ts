import { describe, expect, test } from 'bun:test';
import { buildRevisionText, withHints } from '../../src/lib/diktat/ai-message';

describe('withHints', () => {
  test('puts the notes in front of the transcript', () => {
    expect(withHints('Sprecher 1: Hallo', ' Thema: Inka 4D ')).toBe(
      'Hinweise der Nutzerin oder des Nutzers: Thema: Inka 4D\n\nSprecher 1: Hallo'
    );
  });
  test('leaves the transcript unchanged without notes', () => {
    expect(withHints('Sprecher 1: Hallo', '   ')).toBe('Sprecher 1: Hallo');
  });
});

describe('buildRevisionText', () => {
  test('has the three sections the server prompt expects', () => {
    const text = buildRevisionText('# Alt\n- Punkt', 'Bitte kürzer', 'Sprecher 1: Hallo');
    expect(text).toBe('## Bisheriger Text\n\n# Alt\n- Punkt\n\n## Wunsch\n\nBitte kürzer\n\n## Transkript\n\nSprecher 1: Hallo');
  });
  test('leaves out an empty or very long transcript', () => {
    expect(buildRevisionText('Alt', 'Neu', '')).not.toContain('## Transkript');
    expect(buildRevisionText('Alt', 'Neu', 'x '.repeat(400_000))).not.toContain('## Transkript');
  });
});
