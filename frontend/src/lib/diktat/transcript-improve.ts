/**
 * Diktino: "Transkript mit KI verbessern" for a meeting.
 *
 * The transcript is cut into small parts and each part goes through the
 * server task `verbessern` (mode "woertlich" or "hochdeutsch"). The parts are
 * put back together in order. Nothing is summarised: every line stays.
 * The original transcript is never changed; the result is stored separately.
 */

import { splitTranscript } from './chunking';

export type TranscriptStyle = 'woertlich' | 'hochdeutsch';

/** Small parts keep every answer far below the server's output limit. */
export const IMPROVE_CHUNK_CHARS = 6_000;
/** Parts sent at the same time. */
export const IMPROVE_PARALLEL = 3;
/** An answer shorter than this share of its part is treated as broken. */
const MIN_LENGTH_RATIO = 0.4;
/**
 * Pause between two server calls. The server allows 20 calls per minute and PC,
 * so a long meeting must not send its parts faster than that.
 */
export const MIN_CALL_INTERVAL_MS = 3_500;
/** Waits after a "server busy" answer before trying the same part again. */
const BUSY_RETRY_WAITS_MS = [20_000, 40_000];
const BUSY_MESSAGE = /ausgelastet/i;

export type ImproveRunner = (text: string, mode: TranscriptStyle) => Promise<string>;

export interface ImproveProgress {
  done: number;
  total: number;
}

export interface ImproveOptions {
  chunkChars?: number;
  parallel?: number;
  minIntervalMs?: number;
  busyRetryWaitsMs?: number[];
  sleep?: (ms: number) => Promise<void>;
}

export interface ImproveResult {
  /** Plain text, one line per speaker turn ("Name: Text"). */
  text: string;
  /** Parts where the AI answer looked wrong and the original was kept. */
  keptOriginal: number;
  total: number;
}

/** Plain transcript lines, "Sprecher: Text" when the speaker is known. */
export function transcriptLines(segments: { speaker?: string | null; text?: string | null }[]): string[] {
  return segments
    .map((s) => ({ speaker: s.speaker?.trim(), text: s.text?.trim() }))
    .filter((s) => s.text)
    .map((s) => (s.speaker ? `${s.speaker}: ${s.text}` : (s.text as string)));
}

/** Improve the whole transcript part by part. Rejects if any server call fails. */
export async function improveTranscript(
  text: string,
  mode: TranscriptStyle,
  run: ImproveRunner,
  onProgress?: (progress: ImproveProgress) => void,
  options: ImproveOptions = {}
): Promise<ImproveResult> {
  const {
    chunkChars = IMPROVE_CHUNK_CHARS,
    parallel = IMPROVE_PARALLEL,
    minIntervalMs = MIN_CALL_INTERVAL_MS,
    busyRetryWaitsMs = BUSY_RETRY_WAITS_MS,
    sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)),
  } = options;
  const chunks = splitTranscript(text, chunkChars);
  const out: string[] = new Array(chunks.length);
  let keptOriginal = 0;
  let done = 0;
  let next = 0;
  onProgress?.({ done, total: chunks.length });

  // Calls start at least `minIntervalMs` apart, across all workers.
  let nextStart = 0;
  const call = async (chunk: string): Promise<string> => {
    for (let attempt = 0; ; attempt++) {
      const now = Date.now();
      const start = Math.max(now, nextStart);
      nextStart = start + minIntervalMs;
      if (start > now) await sleep(start - now);
      try {
        return await run(chunk, mode);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        if (!BUSY_MESSAGE.test(message) || attempt >= busyRetryWaitsMs.length) throw error;
        await sleep(busyRetryWaitsMs[attempt]);
      }
    }
  };

  let failed = false;
  const worker = async () => {
    while (next < chunks.length && !failed) {
      const i = next++;
      let answer: string;
      try {
        answer = (await call(chunks[i])).trim();
      } catch (error) {
        failed = true;
        throw error;
      }
      if (answer.length < chunks[i].trim().length * MIN_LENGTH_RATIO) {
        out[i] = chunks[i].trim();
        keptOriginal++;
      } else {
        out[i] = answer;
      }
      done++;
      onProgress?.({ done, total: chunks.length });
    }
  };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(parallel, chunks.length)) }, worker));
  return { text: out.join('\n'), keptOriginal, total: chunks.length };
}

const SPEAKER_LINE = /^([^:\n*#]{1,60}):\s+(.*)$/;

/** Markdown for display and export: one paragraph per line, speaker in bold. */
export function transcriptToMarkdown(text: string): string {
  return text
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const m = SPEAKER_LINE.exec(line);
      return m ? `**${m[1].trim()}:** ${m[2]}` : line;
    })
    .join('\n\n');
}
