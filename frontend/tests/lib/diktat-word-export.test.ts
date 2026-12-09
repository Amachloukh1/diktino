import { describe, expect, test } from 'bun:test';
import { inflateRawSync } from 'node:zlib';
import { exportFileName, transcriptToMarkdown } from '../../src/lib/diktat/word-export';
import { buildDocxBytes } from '../../src/lib/diktat/docx-export';
import { parseMarkdownBlocks } from '../../src/lib/diktat/markdown-blocks';
import { parseParticipants } from '../../src/components/MeetingDetails/ParticipantsEditor';
import type { Transcript } from '../../src/types';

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

const t = (id: string, start: number, text: string, speaker?: string): Transcript =>
  ({ id, text, timestamp: '', audio_start_time: start, speaker } as Transcript);

describe('transcript Word export', () => {
  test('one paragraph per speaker turn with time and name', () => {
    const md = transcriptToMarkdown([
      t('1', 0, 'Guten Morgen.', 'Frau Weber'),
      t('2', 4, 'Wir beginnen.', 'Frau Weber'),
      t('3', 75, '- Ich habe *eine* Frage.', 'Sprecher 2'),
      t('4', 3725, 'Ende.'),
    ]);
    expect(md).toBe(
      '**[00:00] Frau Weber:** Guten Morgen. Wir beginnen.\n\n' +
        '**[01:15] Sprecher 2:** \\- Ich habe \\*eine\\* Frage.\n\n' +
        '**[1:02:05]** Ende.'
    );
    const blocks = parseMarkdownBlocks(md);
    expect(blocks.length).toBe(3);
    expect(blocks.every((b) => b.type === 'paragraph')).toBe(true);
  });

  test('docx lists participants and the transcript text', async () => {
    const bytes = await buildDocxBytes({
      title: 'Transkript',
      meetingTitle: 'Teamsitzung',
      date: '2026-12-02T09:00:00Z',
      participants: ['Frau Weber', 'Herr Kai'],
      markdown: transcriptToMarkdown([t('1', 0, 'Hallo zusammen.', 'Frau Weber')]),
    });
    const xml = readZip(bytes).get('word/document.xml') ?? '';
    expect(xml).toContain('Teilnehmende: ');
    expect(xml).toContain('Frau Weber, Herr Kai');
    expect(xml).toContain('Hallo zusammen.');
  });

  test('file names drop characters Windows does not allow', () => {
    expect(exportFileName(['Transkript', 'Team: A/B?', '2026-12-02'])).toBe('Transkript Team AB 2026-12-02');
  });

  test('participants are split on commas and lines, without duplicates', () => {
    expect(parseParticipants('Frau Weber,  Herr  Kai\nfrau weber; ;Anna')).toEqual(['Frau Weber', 'Herr Kai', 'Anna']);
  });
});
