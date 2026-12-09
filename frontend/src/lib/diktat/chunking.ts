import { t } from '@/i18n';
/**
 * Diktino: split very long transcripts for the server text tasks.
 *
 * The server limits request size. Transcripts longer than `LONG_TRANSCRIPT_CHARS`
 * are cut into chunks at line (or, if needed, word) boundaries; each chunk is
 * summarised with `zusammenfassung`, and the final task runs on the combined
 * partial summaries.
 */

export const LONG_TRANSCRIPT_CHARS = 100_000;
/** Chunk size; below the threshold so every request stays well under the limit. */
export const CHUNK_CHARS = 80_000;

function hardSplit(line: string, maxChars: number): string[] {
  const parts: string[] = [];
  let rest = line;
  while (rest.length > maxChars) {
    let cut = rest.lastIndexOf(' ', maxChars);
    if (cut < maxChars / 2) cut = maxChars;
    parts.push(rest.slice(0, cut).trim());
    rest = rest.slice(cut).trim();
  }
  if (rest) parts.push(rest);
  return parts;
}

/** Split `text` into chunks of at most `maxChars` characters, keeping lines whole when possible. */
export function splitTranscript(text: string, maxChars = CHUNK_CHARS): string[] {
  if (maxChars <= 0) throw new Error('maxChars must be positive');
  if (text.length <= maxChars) return text.trim() ? [text] : [];
  const chunks: string[] = [];
  let current = '';
  const flush = () => {
    if (current.trim()) chunks.push(current);
    current = '';
  };
  for (const line of text.split('\n')) {
    const pieces = line.length > maxChars ? hardSplit(line, maxChars) : [line];
    for (const piece of pieces) {
      const next = current ? `${current}\n${piece}` : piece;
      if (next.length > maxChars) {
        flush();
        current = piece;
      } else {
        current = next;
      }
    }
  }
  flush();
  return chunks;
}

export function needsChunking(text: string, threshold = LONG_TRANSCRIPT_CHARS): boolean {
  return text.length > threshold;
}

/** Text sent for the final task after the chunks were summarised. */
export function combinePartialSummaries(summaries: string[]): string {
  if (summaries.length === 1) return summaries[0];
  return summaries
    .map((summary, i) => `Teil ${i + 1} von ${summaries.length} der Besprechung (Zusammenfassung):\n\n${summary.trim()}`)
    .join('\n\n---\n\n');
}

export type TaskRunner = (task: string, text: string) => Promise<string>;

export interface ChunkProgress {
  /** 1-based step, out of `total`. */
  step: number;
  total: number;
  label: string;
}

/**
 * Run `task` on `text`. Long texts are summarised chunk by chunk first.
 * `run` is the server call (injected for tests).
 */
export async function runTaskWithChunking(
  task: string,
  text: string,
  run: TaskRunner,
  onProgress?: (progress: ChunkProgress) => void,
  threshold = LONG_TRANSCRIPT_CHARS,
  chunkChars = CHUNK_CHARS
): Promise<string> {
  if (!needsChunking(text, threshold)) {
    onProgress?.({ step: 1, total: 1, label: t("Text wird erstellt …") });
    return run(task, text);
  }
  const chunks = splitTranscript(text, chunkChars);
  const total = chunks.length + 1;
  const partials: string[] = [];
  for (let i = 0; i < chunks.length; i++) {
    onProgress?.({
      step: i + 1,
      total,
      label: t("Teil {0} von {1} wird zusammengefasst …", i + 1, chunks.length),
    });
    partials.push(await run('zusammenfassung', chunks[i]));
  }
  onProgress?.({ step: total, total, label: t("Gesamttext wird erstellt …") });
  return run(task, combinePartialSummaries(partials));
}
