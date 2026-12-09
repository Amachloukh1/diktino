import { describe, expect, test } from 'bun:test';
import {
  improveTranscript,
  transcriptLines,
  transcriptToMarkdown,
} from '../../src/lib/diktat/transcript-improve';

describe('transcriptLines', () => {
  test('adds the speaker and drops empty segments', () => {
    expect(
      transcriptLines([
        { speaker: 'Sprecher 1', text: ' Hallo ' },
        { speaker: null, text: 'ohne Name' },
        { speaker: 'Sprecher 2', text: '  ' },
      ])
    ).toEqual(['Sprecher 1: Hallo', 'ohne Name']);
  });
});

describe('improveTranscript', () => {
  const lines = Array.from({ length: 30 }, (_, i) => `Sprecher ${(i % 2) + 1}: Satz nummer ${i} ähm hier`);
  const text = lines.join('\n');

  test('improves every part, keeps the order and passes the mode', async () => {
    const modes: string[] = [];
    const progress: number[] = [];
    const result = await improveTranscript(
      text,
      'hochdeutsch',
      async (chunk, mode) => {
        modes.push(mode);
        await new Promise((r) => setTimeout(r, Math.random() * 5));
        return chunk.replace(/ ähm/g, '');
      },
      (p) => progress.push(p.done),
      { chunkChars: 200, parallel: 3, minIntervalMs: 0 }
    );
    expect(result.total).toBeGreaterThan(3);
    expect(result.keptOriginal).toBe(0);
    expect(result.text).toBe(lines.map((l) => l.replace(' ähm', '')).join('\n'));
    expect(new Set(modes)).toEqual(new Set(['hochdeutsch']));
    expect(progress.at(-1)).toBe(result.total);
  });

  test('keeps the original part when the answer is much too short', async () => {
    const result = await improveTranscript(text, 'woertlich', async () => 'Ok.', undefined, {
      chunkChars: 200,
      parallel: 2,
      minIntervalMs: 0,
    });
    expect(result.keptOriginal).toBe(result.total);
    expect(result.text).toBe(text);
  });

  test('fails when the server fails', async () => {
    await expect(
      improveTranscript(text, 'woertlich', async () => {
        throw new Error('offline');
      }, undefined, { chunkChars: 200, minIntervalMs: 0 })
    ).rejects.toThrow('offline');
  });

  test('waits and tries again when the server is busy', async () => {
    const waits: number[] = [];
    let calls = 0;
    const result = await improveTranscript(
      'Sprecher 1: Hallo zusammen',
      'woertlich',
      async (chunk) => {
        calls++;
        if (calls === 1) throw new Error('Der KI-Anbieter ist gerade ausgelastet.');
        return chunk;
      },
      undefined,
      { minIntervalMs: 0, busyRetryWaitsMs: [7], sleep: async (ms) => void waits.push(ms) }
    );
    expect(result.text).toBe('Sprecher 1: Hallo zusammen');
    expect(waits).toEqual([7]);
  });

  test('spaces the calls apart', async () => {
    const waits: number[] = [];
    await improveTranscript(text, 'woertlich', async (c) => c, undefined, {
      chunkChars: 200,
      parallel: 1,
      minIntervalMs: 60_000,
      sleep: async (ms) => void waits.push(ms),
    });
    expect(waits.length).toBeGreaterThan(2);
    expect(waits.every((ms) => ms > 50_000)).toBe(true);
  });
});

describe('transcriptToMarkdown', () => {
  test('one paragraph per line with the speaker in bold', () => {
    expect(transcriptToMarkdown('Frau Müller: Guten Tag.\n\nohne Name')).toBe(
      '**Frau Müller:** Guten Tag.\n\nohne Name'
    );
  });
});
