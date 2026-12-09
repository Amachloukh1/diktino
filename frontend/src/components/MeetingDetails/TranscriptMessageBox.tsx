"use client";

import { t, tSpeaker, getLang, getLocale } from '@/i18n';
/**
 * Diktino: message box under the transcript.
 * "Sprecher 1 ist Frau Müller" renames a speaker for this meeting; any other
 * text is stored as the user's own note (Anmerkung). Nothing goes to the
 * server here, and the spoken text is never changed.
 */
import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { ChevronDown, ChevronRight, Loader2, Pencil, Send, StickyNote, Trash2 } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import {
  parseNotes,
  parseTranscriptMessage,
  serializeNotes,
  TranscriptNote,
} from '@/lib/diktat/transcript-message';

const NOTES_TASK = 'anmerkungen';

export async function fetchNotes(meetingId: string): Promise<TranscriptNote[]> {
  const stored = await invoke<Array<{ task: string; markdown: string }>>('diktat_get_ai_results', { meetingId });
  return parseNotes(stored.find((r) => r.task === NOTES_TASK)?.markdown);
}

function formatAt(at: string): string {
  const d = new Date(at);
  if (!at || Number.isNaN(d.getTime())) return '';
  return d.toLocaleString(getLocale(), { dateStyle: 'short', timeStyle: 'short' });
}

interface TranscriptMessageBoxProps {
  meetingId: string;
  knownSpeakers: string[];
}

export function TranscriptMessageBox({ meetingId, knownSpeakers }: TranscriptMessageBoxProps) {
  const [notes, setNotes] = useState<TranscriptNote[]>([]);
  const [message, setMessage] = useState('');
  const [sending, setSending] = useState(false);
  // Notes stay folded away so they do not take room from the transcript.
  const [showNotes, setShowNotes] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    let active = true;
    setNotes([]);
    fetchNotes(meetingId)
      .then((n) => active && setNotes(n))
      .catch(() => active && setNotes([]));
    return () => {
      active = false;
    };
  }, [meetingId]);

  const saveNotes = useCallback(
    async (next: TranscriptNote[]) => {
      await invoke('diktat_save_ai_result', { meetingId, task: NOTES_TASK, markdown: serializeNotes(next) });
      setNotes(next);
    },
    [meetingId]
  );

  const send = async () => {
    const text = message.trim();
    if (!text || sending) return;
    setSending(true);
    try {
      const { renames, note } = parseTranscriptMessage(text, knownSpeakers);
      for (const r of renames) {
        await invoke('rename_speaker', { meetingId, from: r.from, to: r.to });
      }
      if (note) await saveNotes([...notes, { at: new Date().toISOString(), text: note }]);
      setMessage('');
      const parts = [
        ...renames.map((r) => t("„{0}“ heißt jetzt „{1}“", tSpeaker(r.from), r.to)),
        ...(note ? [t("Anmerkung gespeichert")] : []),
      ];
      toast.success(parts.join('. ') + '.');
    } catch (e) {
      toast.error(typeof e === 'string' ? e : t("Die Nachricht konnte nicht gespeichert werden."));
    } finally {
      setSending(false);
      // The box is disabled while sending, which drops the focus: give it back.
      setTimeout(() => inputRef.current?.focus(), 0);
    }
  };

  const remove = async (index: number) => {
    try {
      await saveNotes(notes.filter((_, i) => i !== index));
    } catch {
      toast.error(t("Die Anmerkung konnte nicht gelöscht werden."));
    }
  };

  const edit = async (index: number) => {
    setMessage(notes[index].text);
    await remove(index);
  };

  return (
    <div className="border-t border-gray-200 p-2 space-y-2">
      {notes.length > 0 && (
        <div>
          <button
            type="button"
            className="flex items-center gap-1 text-sm font-medium text-gray-700 hover:text-gray-900"
            aria-expanded={showNotes}
            onClick={() => setShowNotes((v) => !v)}
          >
            {showNotes ? <ChevronDown className="h-4 w-4" aria-hidden /> : <ChevronRight className="h-4 w-4" aria-hidden />}
            <StickyNote className="h-4 w-4 text-amber-600" aria-hidden />
            {t("Eigene Anmerkungen")} ({notes.length})
          </button>
          {showNotes && (
            <ul className="mt-1 max-h-32 overflow-y-auto space-y-1" aria-label={t("Eigene Anmerkungen")}>
              {notes.map((n, i) => (
                <li key={`${n.at}-${i}`} className="flex items-start gap-2 rounded-md border border-amber-200 bg-amber-50 px-2 py-1 text-sm text-amber-900">
                  <span className="flex-1">
                    {formatAt(n.at) && <span className="text-xs text-amber-700">{formatAt(n.at)} · </span>}
                    {n.text}
                  </span>
                  <button type="button" className="p-1 hover:text-amber-700" title={t("Bearbeiten")} onClick={() => void edit(i)}>
                    <Pencil className="h-3.5 w-3.5" />
                  </button>
                  <button type="button" className="p-1 hover:text-red-700" title={t("Löschen")} onClick={() => void remove(i)}>
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      <label htmlFor="transcript-message" className="block text-sm font-medium text-gray-900">
        {t("Sprecher benennen oder eigene Anmerkung")}
      </label>
      <div className="flex items-end gap-2">
        <Textarea
          id="transcript-message"
          ref={inputRef}
          value={message}
          onChange={(e) => setMessage(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
          placeholder={t("z. B. „Sprecher 1 ist Frau Müller“ oder eine eigene Anmerkung")}
          className="min-h-[56px] text-sm"
          disabled={sending}
          spellCheck
          lang={getLang()}
        />
        <Button size="sm" onClick={() => void send()} disabled={sending || !message.trim()}>
          {sending ? <Loader2 className="animate-spin" /> : <Send />}
          {t("Senden")}
        </Button>
      </div>
      <p className="text-xs text-gray-500">
        {t("Enter = senden. Namen gelten nur für diese Besprechung. Anmerkungen werden bei Zusammenfassung und Protokoll berücksichtigt; das Gesagte bleibt unverändert.")}
      </p>
    </div>
  );
}
