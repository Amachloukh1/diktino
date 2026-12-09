// Message box under the transcript: speaker names and the user's own notes.
// Parsed locally; nothing is sent to the server.

export interface SpeakerRename {
  from: string;
  to: string;
}

export interface TranscriptNote {
  /** ISO time the note was written. */
  at: string;
  text: string;
}

const RENAME = /^(.+?)\s*(?:=|:|\bist\b|\bheißt\b|\bheisst\b|\best\b|\bis\b)\s*(.+?)[.!]?$/i;
const SPEAKER_LABEL = /^(?:sprecher|speaker|sprecherin|intervenant|intervenante|locuteur)\s*(\d+)$/i;

/**
 * Split a message into speaker renames ("Sprecher 1 ist Frau Müller",
 * "Sprecher 2 = Herr Kai", or "<known name> ist <new name>") and a note
 * (everything else). Parts are separated by line breaks or ";".
 */
export function parseTranscriptMessage(
  message: string,
  knownSpeakers: string[]
): { renames: SpeakerRename[]; note: string } {
  const known = new Map(knownSpeakers.map((s) => [s.trim().toLowerCase(), s]));
  const renames: SpeakerRename[] = [];
  const rest: string[] = [];
  for (const raw of message.split(/[;\n]/)) {
    const part = raw.replace(/\s+/g, ' ').trim();
    if (!part) continue;
    const m = RENAME.exec(part);
    if (m) {
      const left = m[1].trim();
      const to = m[2].trim().replace(/^[„"']|[“"']$/g, '').trim();
      const label = SPEAKER_LABEL.exec(left);
      const from = label ? `Sprecher ${label[1]}` : known.get(left.toLowerCase());
      if (from && to && to.length <= 60 && to.toLowerCase() !== from.toLowerCase()) {
        renames.push({ from: known.get(from.toLowerCase()) ?? from, to });
        continue;
      }
    }
    rest.push(part);
  }
  return { renames, note: rest.join(' ') };
}

/** Notes are stored as JSON in the meeting's "anmerkungen" result. */
export function parseNotes(stored: string | undefined): TranscriptNote[] {
  if (!stored?.trim()) return [];
  try {
    const value = JSON.parse(stored);
    if (!Array.isArray(value)) return [];
    return value
      .filter((n) => n && typeof n.text === 'string' && n.text.trim())
      .map((n) => ({ at: typeof n.at === 'string' ? n.at : '', text: n.text.trim() }));
  } catch {
    return [];
  }
}

export function serializeNotes(notes: TranscriptNote[]): string {
  return notes.length ? JSON.stringify(notes) : '';
}

/** One line for the AI, in front of the transcript. */
export function notesForAi(notes: TranscriptNote[]): string {
  if (!notes.length) return '';
  return `Anmerkungen der Nutzerin oder des Nutzers: ${notes.map((n) => n.text).join(' | ')}`;
}
