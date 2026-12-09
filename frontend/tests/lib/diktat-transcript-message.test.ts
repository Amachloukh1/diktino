import { describe, expect, test } from 'bun:test';
import { notesForAi, parseNotes, parseTranscriptMessage, serializeNotes } from '../../src/lib/diktat/transcript-message';

const known = ['Sprecher 1', 'Sprecher 2', 'Frau Weber'];

describe('parseTranscriptMessage', () => {
  test('speaker names in several forms', () => {
    expect(parseTranscriptMessage('Sprecher 1 ist Frau Müller', known).renames).toEqual([{ from: 'Sprecher 1', to: 'Frau Müller' }]);
    expect(parseTranscriptMessage('sprecher 2 = Herr Kai.', known).renames).toEqual([{ from: 'Sprecher 2', to: 'Herr Kai' }]);
    expect(parseTranscriptMessage('Sprecher 3: Frau Lange', known).renames).toEqual([{ from: 'Sprecher 3', to: 'Frau Lange' }]);
    expect(parseTranscriptMessage('Frau Weber ist Frau Schmidt', known).renames).toEqual([{ from: 'Frau Weber', to: 'Frau Schmidt' }]);
  });
  test('French, English and German phrasings', () => {
    const one = (msg: string) => parseTranscriptMessage(msg, known).renames;
    const ahmed = [{ from: 'Sprecher 1', to: 'Ahmed' }];
    expect(one("Intervenant 1 s'appelle Ahmed")).toEqual(ahmed);
    expect(one('Intervenant 1 s’appelle Ahmed')).toEqual(ahmed);
    expect(one("Intervenant 1, c'est Ahmed")).toEqual(ahmed);
    expect(one('Intervenant 1 est Ahmed.')).toEqual(ahmed);
    expect(one('Intervenant 1 devient Ahmed')).toEqual(ahmed);
    expect(one('Intervenant 1 Ahmed')).toEqual(ahmed);
    expect(one('intervenant 1 -> Ahmed')).toEqual(ahmed);
    expect(one('Intervenant 1 → Ahmed')).toEqual(ahmed);
    expect(one('renomme intervenant 1 en Ahmed')).toEqual(ahmed);
    expect(one('Speaker 1 is called Ahmed')).toEqual(ahmed);
    expect(one('rename speaker 1 to Ahmed')).toEqual(ahmed);
    expect(one('Sprecher 1 heißt Ahmed')).toEqual(ahmed);
    expect(one('Sprecher 1 umbenennen in Ahmed')).toEqual(ahmed);
    expect(one('Intervenant 2 « Mme Martin »')).toEqual([{ from: 'Sprecher 2', to: 'Mme Martin' }]);
  });
  test('French sentences stay notes', () => {
    for (const msg of ['test not', 'Le budget est encore ouvert', 'Intervenant 1 Ahmed est arrivé en retard', 'On a parlé du planning', 'Intervenant 1 a parlé du budget']) {
      expect(parseTranscriptMessage(msg, known).renames).toEqual([]);
    }
  });
  test('several parts and a note', () => {
    const r = parseTranscriptMessage('Sprecher 1 ist Frau Müller; Sprecher 2 ist Herr Kai\nDie Entscheidung hängt vom Budget 2027 ab', known);
    expect(r.renames).toHaveLength(2);
    expect(r.note).toBe('Die Entscheidung hängt vom Budget 2027 ab');
  });
  test('a normal sentence with "ist" stays a note', () => {
    const r = parseTranscriptMessage('Das Budget ist noch offen', known);
    expect(r.renames).toEqual([]);
    expect(r.note).toBe('Das Budget ist noch offen');
  });
});

describe('notes storage', () => {
  test('round trip and AI line', () => {
    const notes = [{ at: '2026-12-09T09:00:00Z', text: 'Budget offen' }, { at: '', text: 'Termin folgt' }];
    expect(parseNotes(serializeNotes(notes))).toEqual(notes);
    expect(parseNotes('kaputt')).toEqual([]);
    expect(serializeNotes([])).toBe('');
    expect(notesForAi(notes)).toBe('Anmerkungen der Nutzerin oder des Nutzers: Budget offen | Termin folgt');
  });
});
