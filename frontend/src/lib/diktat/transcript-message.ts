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

const SEPARATORS = [
  '=>', '->', '→', '=', ':',
  "\\bs['’]appelle\\b", "\\bc['’]est\\b", '\\bdevient\\b', '\\best\\b',
  '\\bheißt\\b', '\\bheisst\\b', '\\bwird zu\\b', '\\bist\\b',
  '\\bis called\\b', '\\bis named\\b', '\\bbecomes\\b', '\\bis\\b',
];
const RENAME = new RegExp(`^(.+?)\\s*(?:${SEPARATORS.join('|')})\\s*(.+?)[.!]?$`, 'i');
/** "renomme Intervenant 1 en Ahmed", "rename Speaker 1 to Ahmed", "Sprecher 1 umbenennen in Ahmed". */
const RENAME_VERB = [
  /^(?:renomme[rz]?|renommer)\s+(.+?)\s+en\s+(.+?)[.!]?$/i,
  /^rename\s+(.+?)\s+(?:to|as)\s+(.+?)[.!]?$/i,
  /^benenne\s+(.+?)\s+in\s+(.+?)\s+um[.!]?$/i,
  /^(.+?)\s+umbenennen\s+in\s+(.+?)[.!]?$/i,
];
const LABEL_WORDS = 'sprecher|sprecherin|speaker|intervenant|intervenante|locuteur|locutrice';
const SPEAKER_LABEL = new RegExp(`^(?:${LABEL_WORDS})\\s*(\\d+)$`, 'i');
/** "Intervenant 1 Ahmed": a speaker label directly followed by a name. */
const LABEL_THEN_NAME = new RegExp(`^(\\p{L}+\\s*\\d+)[\\s,]+([„"«]?\\s*\\p{Lu}[\\p{L}.'’ -]*?\\s*[“"»]?)$`, 'u');

function splitRename(part: string): [string, string][] {
  const out: [string, string][] = [];
  for (const re of RENAME_VERB) {
    const m = re.exec(part);
    if (m) out.push([m[1], m[2]]);
  }
  const m = RENAME.exec(part);
  if (m) out.push([m[1], m[2]]);
  // Only when no separator word is present, so "Intervenant 1 Ahmed est en retard" stays a note.
  const l = m ? null : LABEL_THEN_NAME.exec(part);
  if (l && SPEAKER_LABEL.test(l[1]) && l[2].trim().split(/\s+/).length <= 4) out.push([l[1], l[2]]);
  return out;
}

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
    let renamed = false;
    for (const [rawLeft, rawTo] of splitRename(part)) {
      const left = rawLeft.trim().replace(/[\s,]+$/, '').replace(/^[„"'«]\s*|\s*[“"'»]$/g, '');
      const to = rawTo.trim().replace(/^[„"'«]\s*|\s*[“"'»]$/g, '').trim();
      const label = SPEAKER_LABEL.exec(left);
      const from = label ? `Sprecher ${label[1]}` : known.get(left.toLowerCase());
      if (from && to && to.length <= 60 && to.toLowerCase() !== from.toLowerCase()) {
        renames.push({ from: known.get(from.toLowerCase()) ?? from, to });
        renamed = true;
        break;
      }
    }
    if (renamed) continue;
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
