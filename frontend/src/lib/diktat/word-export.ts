import { tSpeaker } from '@/i18n';
/**
 * Diktino: Word export (.docx) of the meeting transcript and of the
 * KI-Zusammenfassung, saved through the native save dialog.
 */
import { invoke } from '@tauri-apps/api/core';
import type { Transcript } from '@/types';
import type { DocxExportOptions } from './docx-export';

/** All transcript lines of a meeting (not only the loaded page). */
export async function fetchAllTranscripts(meetingId: string): Promise<Transcript[]> {
  const first = await invoke<{ transcripts: Transcript[]; total_count: number }>(
    'api_get_meeting_transcripts',
    { meetingId, limit: 1, offset: 0 }
  );
  if (!first.total_count) return [];
  const all = await invoke<{ transcripts: Transcript[] }>('api_get_meeting_transcripts', {
    meetingId,
    limit: first.total_count,
    offset: 0,
  });
  return all.transcripts;
}

function clock(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}

/** Characters that would otherwise be read as Markdown formatting. */
function escapeMarkdown(text: string): string {
  return text
    .replace(/([\\*_`|[\]])/g, '\\$1')
    .replace(/^([#>+\-])/, '\\$1')
    .replace(/^(\d+)\./, '$1\\.');
}

/** Participants list of a meeting; empty when none or on error. */
export async function fetchParticipants(meetingId: string): Promise<string[]> {
  try {
    return await invoke<string[]>('diktat_get_participants', { meetingId });
  } catch {
    return [];
  }
}

/**
 * Transcript as Markdown: one paragraph per speaker turn, starting with the
 * time and the speaker ("**[01:15] Frau Weber:** …").
 */
export function transcriptToMarkdown(transcripts: Transcript[]): string {
  const paragraphs: string[] = [];
  let lastSpeaker: string | undefined;
  for (const t of transcripts) {
    const text = t.text?.trim();
    if (!text) continue;
    const speaker = t.speaker?.trim() || undefined;
    const sameTurn = paragraphs.length > 0 && speaker === lastSpeaker;
    if (sameTurn) {
      paragraphs[paragraphs.length - 1] += ` ${escapeMarkdown(text)}`;
      continue;
    }
    const time = typeof t.audio_start_time === 'number' ? `[${clock(t.audio_start_time)}]` : '';
    const label = [time, speaker ? `${escapeMarkdown(tSpeaker(speaker))}:` : ''].filter(Boolean).join(' ');
    paragraphs.push(label ? `**${label}** ${escapeMarkdown(text)}` : escapeMarkdown(text));
    lastSpeaker = speaker;
  }
  return paragraphs.join('\n\n');
}

/** File name without characters Windows does not allow. */
export function exportFileName(parts: (string | undefined)[]): string {
  return parts
    .map((p) => p?.trim())
    .filter(Boolean)
    .join(' ')
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, '')
    .slice(0, 120);
}

export function isoDay(date: string | Date | undefined | null): string {
  const d = date ? new Date(date) : new Date();
  if (Number.isNaN(d.getTime())) return '';
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Build the Word file and ask where to save it. Returns false if cancelled. */
export async function saveWordFile(fileName: string, options: DocxExportOptions): Promise<boolean> {
  const { buildDocxBytes } = await import('./docx-export');
  const bytes = await buildDocxBytes(options);
  const path = await invoke<string | null>('diktat_save_export', {
    suggestedName: fileName,
    extension: 'docx',
    data: Array.from(bytes),
  });
  return !!path;
}
