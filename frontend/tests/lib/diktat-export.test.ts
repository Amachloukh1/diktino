import { describe, expect, test } from 'bun:test';
import { inflateRawSync } from 'node:zlib';
import {
  combinePartialSummaries,
  needsChunking,
  runTaskWithChunking,
  splitTranscript,
} from '../../src/lib/diktat/chunking';
import { markdownToPlainText, parseMarkdownBlocks } from '../../src/lib/diktat/markdown-blocks';
import { buildDocxBytes, formatGermanDate } from '../../src/lib/diktat/docx-export';

/** Minimal ZIP reader (central directory) so the test needs no extra dependency. */
function readZip(bytes: Uint8Array): Map<string, string> {
  const buf = Buffer.from(bytes);
  const files = new Map<string, string>();
  let eocd = buf.length - 22;
  while (eocd >= 0 && buf.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  const count = buf.readUInt16LE(eocd + 10);
  let offset = buf.readUInt32LE(eocd + 16);
  for (let i = 0; i < count; i++) {
    const method = buf.readUInt16LE(offset + 10);
    const compressedSize = buf.readUInt32LE(offset + 20);
    const nameLength = buf.readUInt16LE(offset + 28);
    const extraLength = buf.readUInt16LE(offset + 30);
    const commentLength = buf.readUInt16LE(offset + 32);
    const localOffset = buf.readUInt32LE(offset + 42);
    const name = buf.toString('utf8', offset + 46, offset + 46 + nameLength);
    const localNameLength = buf.readUInt16LE(localOffset + 26);
    const localExtraLength = buf.readUInt16LE(localOffset + 28);
    const start = localOffset + 30 + localNameLength + localExtraLength;
    const data = buf.subarray(start, start + compressedSize);
    files.set(name, (method === 8 ? inflateRawSync(data) : data).toString('utf8'));
    offset += 46 + nameLength + extraLength + commentLength;
  }
  return files;
}

const SAMPLE = `# Protokoll

## Teilnehmende
- Frau A.
- Herr B.
  - Vertretung: Frau C.

## Beschlüsse
1. Dienstplan wird **ab Januar** umgestellt.
2. Elternabend am *12. März*.

| Aufgabe | Wer | Bis wann |
| --- | --- | --- |
| Einladung schreiben | Frau A. | 15.01. |
| Raum buchen | Herr B. | 20.01. |

- [x] Protokoll verschickt
- [ ] Rückmeldung einholen
`;

describe('splitTranscript / chunked tasks', () => {
  test('short text is one chunk', () => {
    expect(splitTranscript('a\nb', 10)).toEqual(['a\nb']);
    expect(splitTranscript('   ', 10)).toEqual([]);
  });

  test('chunks respect the limit, keep lines whole and lose no text', () => {
    const lines = Array.from({ length: 50 }, (_, i) => `Zeile ${i} ${'x'.repeat(i % 7)}`);
    const text = lines.join('\n');
    const chunks = splitTranscript(text, 60);
    expect(chunks.length).toBeGreaterThan(1);
    for (const chunk of chunks) expect(chunk.length).toBeLessThanOrEqual(60);
    expect(chunks.join('\n')).toBe(text);
  });

  test('overlong single lines are split at word boundaries', () => {
    const text = Array.from({ length: 40 }, (_, i) => `wort${i}`).join(' ');
    const chunks = splitTranscript(text, 50);
    for (const chunk of chunks) expect(chunk.length).toBeLessThanOrEqual(50);
    expect(chunks.join(' ').split(' ')).toEqual(text.split(' '));
  });

  test('long transcripts are summarised per chunk, then the final task runs once', async () => {
    const calls: { task: string; length: number }[] = [];
    const run = async (task: string, text: string) => {
      calls.push({ task, length: text.length });
      return `ergebnis-${calls.length}`;
    };
    const text = Array.from({ length: 30 }, () => 'y'.repeat(9)).join('\n'); // 299 chars
    expect(needsChunking(text, 100)).toBe(true);
    const result = await runTaskWithChunking('protokoll', text, run, undefined, 100, 100);
    const final = calls[calls.length - 1];
    expect(final.task).toBe('protokoll');
    expect(calls.slice(0, -1).every((c) => c.task === 'zusammenfassung' && c.length <= 100)).toBe(true);
    expect(calls.length).toBeGreaterThan(2);
    expect(result).toBe(`ergebnis-${calls.length}`);
  });

  test('short transcripts go straight to the task', async () => {
    const tasks: string[] = [];
    await runTaskWithChunking('zusammenfassung', 'kurz', async (t) => { tasks.push(t); return 'ok'; });
    expect(tasks).toEqual(['zusammenfassung']);
  });

  test('combined summaries are labelled in German', () => {
    expect(combinePartialSummaries(['A', 'B'])).toContain('Teil 2 von 2');
    expect(combinePartialSummaries(['nur'])).toBe('nur');
  });
});

describe('markdown blocks', () => {
  test('parses headings, nested lists, ordered lists, tables and tasks', () => {
    const blocks = parseMarkdownBlocks(SAMPLE);
    const types = blocks.map((b) => b.type);
    expect(types.filter((t) => t === 'heading').length).toBe(3);
    const nested = blocks.find((b) => b.type === 'list-item' && b.level === 1);
    expect(nested).toBeTruthy();
    const ordered = blocks.filter((b) => b.type === 'list-item' && b.ordered);
    expect(ordered.length).toBe(2);
    const table = blocks.find((b) => b.type === 'table');
    expect(table && table.type === 'table' && table.rows.length).toBe(2);
    const tasks = blocks.filter((b) => b.type === 'list-item' && b.checked !== undefined);
    expect(tasks.length).toBe(2);
    const bold = blocks.flatMap((b) => ('runs' in b ? b.runs : [])).find((r) => r.bold);
    expect(bold?.text).toBe('ab Januar');
  });

  test('plain text drops Markdown markers', () => {
    const text = markdownToPlainText(SAMPLE);
    expect(text).not.toContain('**');
    expect(text).not.toContain('## ');
    expect(text).toContain('• Frau A.');
    expect(text).toContain('1. Dienstplan wird ab Januar umgestellt.');
    expect(text).toContain('[x] Protokoll verschickt');
    expect(text).toContain('Einladung schreiben');
  });

  test('snake_case words are not italicised', () => {
    const [block] = parseMarkdownBlocks('ein_wert_hier');
    expect(block.type === 'paragraph' && block.runs.every((r) => !r.italic)).toBe(true);
  });
});

describe('docx export', () => {
  test('formats German dates', () => {
    expect(formatGermanDate('2026-12-01T10:00:00Z')).toContain('Dezember 2026');
    expect(formatGermanDate('kein datum')).toBe('');
  });

  test('builds a valid docx with header, title, meta data, lists and table', async () => {
    const bytes = await buildDocxBytes({
      title: 'Protokoll',
      meetingTitle: 'Teamsitzung Kita',
      date: '2026-12-01T10:00:00Z',
      markdown: SAMPLE,
    });
    expect(bytes[0]).toBe(0x50); // "PK" zip signature
    expect(bytes[1]).toBe(0x4b);
    const zip = readZip(bytes);
    const document = zip.get('word/document.xml')!;
    expect(document).toContain('Teamsitzung Kita');
    expect(document).toContain('Dezember 2026');
    expect(document).toContain('Beschlüsse');
    expect(document).toContain('<w:tbl>');
    expect(document).toContain('Raum buchen');
    expect(document).toContain('<w:numPr>');
    // The leading "# Protokoll" is not repeated below the title.
    expect(document.split('>Protokoll<').length - 1).toBe(1);
    const headers = [...zip.entries()].filter(([name]) => /word\/header\d*\.xml/.test(name));
    expect(headers.some(([, xml]) => xml.includes('Diktino'))).toBe(true);
    expect(zip.get('word/styles.xml')).toContain('Arial');
    expect([...zip.keys()].some((name) => name.startsWith('word/media/'))).toBe(false);
  });
});
