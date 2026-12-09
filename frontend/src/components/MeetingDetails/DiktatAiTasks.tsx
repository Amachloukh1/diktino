'use client';
import { getLang, t, getLocale } from '@/i18n';

/**
 * Diktino: Zusammenfassung and Protokoll from the user's AI provider.
 *
 * - Calls the Tauri command `diktat_task` (POST {serverUrl}/v1/tasks/{task}).
 * - Very long transcripts are summarised in parts first (see lib/diktat/chunking).
 * - The last result of each task is stored with the meeting
 *   (`diktat_get_ai_results` / `diktat_save_ai_result`) and can be edited.
 * - Export: Word (.docx), text (.txt) and clipboard. Files are written natively
 *   by `diktat_save_export` after a save dialog.
 */

import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { fetchParticipants } from '@/lib/diktat/word-export';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import {
  Check,
  Copy,
  FileDown,
  FileText,
  ListChecks,
  Loader2,
  Pencil,
  Send,
  SpellCheck,
  Undo2,
  X,
} from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import type { Transcript } from '@/types';
import { runTaskWithChunking, needsChunking } from '@/lib/diktat/chunking';
import { markdownToPlainText } from '@/lib/diktat/markdown-blocks';
import { buildRevisionText, withHints } from '@/lib/diktat/ai-message';
import { notesForAi } from '@/lib/diktat/transcript-message';
import { fetchNotes } from './TranscriptMessageBox';
import {
  improveTranscript,
  transcriptLines,
  transcriptToMarkdown,
  type TranscriptStyle,
} from '@/lib/diktat/transcript-improve';

export type DiktatTask = 'zusammenfassung' | 'protokoll' | 'verbessern' | 'ueberarbeiten';
export type StoredDiktatTask = 'zusammenfassung' | 'protokoll' | 'transkript';

const TASK_TITLES: Record<DiktatTask, string> = {
  zusammenfassung: t("Zusammenfassung"),
  protokoll: t("Protokoll"),
  verbessern: t("Verbesserter Text"),
  ueberarbeiten: t("Überarbeiteter Text"),
};

const STORED_TITLES: Record<StoredDiktatTask, string> = {
  zusammenfassung: t("Zusammenfassung"),
  protokoll: t("Protokoll"),
  transkript: t("Verbessertes Transkript"),
};

/** Tasks with a "create" button that summarise the transcript. */
const SUMMARY_TASKS: ('zusammenfassung' | 'protokoll')[] = ['zusammenfassung', 'protokoll'];
const STORED_TASKS: StoredDiktatTask[] = ['zusammenfassung', 'protokoll', 'transkript'];

const STYLE_LABELS: Record<TranscriptStyle, string> = {
  woertlich: t("Wörtlich"),
  hochdeutsch: t("Hochdeutsch"),
};

const FALLBACK_OFFLINE_MESSAGE =
  t("Die KI ist nicht erreichbar. Bitte Internetverbindung bzw. den lokalen KI-Server prüfen. Diktat und Transkription funktionieren weiter.");

function errorMessage(error: unknown, fallback: string): string {
  if (typeof error === 'string' && error) return error;
  if (error instanceof Error && error.message) return error.message;
  return fallback;
}

/** Run a Diktat server task. Rejects with a user-facing German message. */
export async function runDiktatTask(
  task: DiktatTask,
  text: string,
  language: string = getLang(),
  mode?: TranscriptStyle
): Promise<string> {
  try {
    return await invoke<string>('diktat_task', { task, text, language, mode: mode ?? null });
  } catch (error) {
    throw new Error(errorMessage(error, FALLBACK_OFFLINE_MESSAGE));
  }
}

/** Plain transcript lines ("Sprecher: Text"), without notes or participants. */
async function fetchTranscriptLines(meetingId: string): Promise<string[]> {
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
  return transcriptLines(all.transcripts);
}

async function fetchTranscriptText(meetingId: string): Promise<string> {
  const lines = await fetchTranscriptLines(meetingId);
  if (!lines.length) return '';
  // The participants list helps the Protokoll name people correctly.
  const participants = await fetchParticipants(meetingId);
  if (participants.length) lines.unshift(`Teilnehmende: ${participants.join(', ')}`, '');
  // The user's own notes from the transcript side (see TranscriptMessageBox).
  const notes = notesForAi(await fetchNotes(meetingId).catch(() => []));
  if (notes) lines.unshift(notes, '');
  return lines.join('\n');
}

interface StoredResult {
  task: string;
  markdown: string;
  createdAt: string;
  updatedAt: string;
}

type Results = Partial<Record<StoredDiktatTask, { markdown: string; updatedAt?: string }>>;

function isoDay(date: string | undefined): string {
  const d = date ? new Date(date) : new Date();
  if (Number.isNaN(d.getTime())) return '';
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function formatUpdated(value?: string): string {
  if (!value) return '';
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
}

/** Ask where to save and write the file natively. Returns false if cancelled. */
async function saveExport(suggestedName: string, extension: 'docx' | 'txt', data: Uint8Array): Promise<boolean> {
  const path = await invoke<string | null>('diktat_save_export', {
    suggestedName,
    extension,
    data: Array.from(data),
  });
  return !!path;
}

interface DiktatAiResultsPanelProps {
  meetingId: string;
  meetingTitle: string;
  meetingDate?: string;
  hasTranscript: boolean;
}

/**
 * Panel on the meeting page: create, read, edit and export the Zusammenfassung
 * and the Protokoll of this meeting.
 */
export function DiktatAiResultsPanel({
  meetingId,
  meetingTitle,
  meetingDate,
  hasTranscript,
}: DiktatAiResultsPanelProps) {
  const [results, setResults] = useState<Results>({});
  const [activeTask, setActiveTask] = useState<StoredDiktatTask>('protokoll');
  const [runningTask, setRunningTask] = useState<StoredDiktatTask | null>(null);
  const [progressLabel, setProgressLabel] = useState<string>('');
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');
  const [saving, setSaving] = useState(false);
  const [exporting, setExporting] = useState<'docx' | 'txt' | null>(null);
  const [confirmTask, setConfirmTask] = useState<StoredDiktatTask | null>(null);
  // Message to the AI: notes before creating, a change request afterwards.
  const [message, setMessage] = useState('');
  const [revising, setRevising] = useState(false);
  const [previous, setPrevious] = useState<{ task: StoredDiktatTask; markdown: string } | null>(null);
  const [transcriptStyle, setTranscriptStyle] = useState<TranscriptStyle>('woertlich');
  const meetingRef = useRef(meetingId);
  meetingRef.current = meetingId;

  // Load stored results whenever the meeting changes.
  useEffect(() => {
    let cancelled = false;
    setResults({});
    setEditing(false);
    setMessage('');
    setPrevious(null);
    invoke<StoredResult[]>('diktat_get_ai_results', { meetingId })
      .then((stored) => {
        if (cancelled) return;
        const next: Results = {};
        for (const r of stored) {
          if (r.task === 'zusammenfassung' || r.task === 'protokoll' || r.task === 'transkript') {
            next[r.task] = { markdown: r.markdown, updatedAt: r.updatedAt };
          }
        }
        setResults(next);
        if (next.protokoll) setActiveTask('protokoll');
        else if (next.zusammenfassung) setActiveTask('zusammenfassung');
        else if (next.transkript) setActiveTask('transkript');
      })
      .catch((error) => {
        if (!cancelled) console.warn('diktat: could not load stored AI results', error);
      });
    return () => {
      cancelled = true;
    };
  }, [meetingId]);

  const persist = useCallback(async (forMeeting: string, task: StoredDiktatTask, markdown: string) => {
    await invoke('diktat_save_ai_result', { meetingId: forMeeting, task, markdown });
  }, []);

  const generate = useCallback(
    async (task: 'zusammenfassung' | 'protokoll', hints = '') => {
      const forMeeting = meetingId;
      setRunningTask(task);
      setProgressLabel(t("Transkript wird geladen …"));
      try {
        const text = await fetchTranscriptText(forMeeting);
        if (!text) {
          toast.error(t("Für diese Besprechung ist noch kein Transkript vorhanden."));
          return;
        }
        if (needsChunking(text)) {
          toast.info(t("Lange Besprechung"), {
            description: t("Das Transkript wird in Teilen zusammengefasst. Das dauert etwas länger."),
          });
        }
        const markdown = await runTaskWithChunking(
          task,
          withHints(text, hints),
          (taskId, chunk) => runDiktatTask(taskId as DiktatTask, chunk, getLang()),
          (p) => setProgressLabel(p.total > 1 ? `${p.label} (${p.step}/${p.total})` : p.label)
        );
        if (meetingRef.current !== forMeeting) return;
        setResults((prev) => ({ ...prev, [task]: { markdown, updatedAt: new Date().toISOString() } }));
        setActiveTask(task);
        setEditing(false);
        setPrevious(null);
        if (hints) setMessage('');
        try {
          await persist(forMeeting, task, markdown);
        } catch (error) {
          toast.warning(t("{0} wurde erstellt, aber nicht gespeichert", TASK_TITLES[task]), {
            description: errorMessage(error, t("Bitte exportieren oder kopieren Sie den Text.")),
          });
        }
      } catch (error) {
        toast.error(t("{0} nicht möglich", TASK_TITLES[task]), {
          description: errorMessage(error, FALLBACK_OFFLINE_MESSAGE),
          duration: 10000,
        });
      } finally {
        setRunningTask(null);
        setProgressLabel('');
      }
    },
    [meetingId, persist]
  );

  const requestGenerate = (task: StoredDiktatTask) => {
    if (results[task]?.markdown) setConfirmTask(task);
    else if (task === 'transkript') void improve();
    else void generate(task, message);
  };

  /** Second, AI-improved copy of the transcript. The original stays as it is. */
  const improve = async () => {
    const forMeeting = meetingId;
    const style = transcriptStyle;
    setRunningTask('transkript');
    setProgressLabel(t("Transkript wird geladen …"));
    try {
      const lines = await fetchTranscriptLines(forMeeting);
      if (!lines.length) {
        toast.error(t("Für diese Besprechung ist noch kein Transkript vorhanden."));
        return;
      }
      const result = await improveTranscript(
        lines.join('\n'),
        style,
        (chunk, mode) => runDiktatTask('verbessern', chunk, 'auto', mode),
        (p) => setProgressLabel(t("Transkript wird verbessert ({0}) … Teil {1} von {2}", STYLE_LABELS[style], p.done, p.total))
      );
      if (meetingRef.current !== forMeeting) return;
      const markdown = transcriptToMarkdown(result.text);
      setResults((prev) => ({ ...prev, transkript: { markdown, updatedAt: new Date().toISOString() } }));
      setActiveTask('transkript');
      setEditing(false);
      setPrevious(null);
      try {
        await persist(forMeeting, 'transkript', markdown);
      } catch (error) {
        toast.warning(t("Verbessertes Transkript wurde erstellt, aber nicht gespeichert"), {
          description: errorMessage(error, t("Bitte exportieren oder kopieren Sie den Text.")),
        });
      }
      if (result.keptOriginal > 0) {
        toast.warning(t("Transkript verbessert, mit Ausnahmen"), {
          description: t("{0} von {1} Teilen wurden unverändert übernommen, weil die KI-Antwort unvollständig war.", result.keptOriginal, result.total),
          duration: 10000,
        });
      } else {
        toast.success(t("Transkript verbessert ({0}). Das Original bleibt unverändert.", STYLE_LABELS[style]));
      }
    } catch (error) {
      toast.error(t("Transkript verbessern nicht möglich"), {
        description: errorMessage(error, FALLBACK_OFFLINE_MESSAGE),
        duration: 10000,
      });
    } finally {
      setRunningTask(null);
      setProgressLabel('');
    }
  };

  /** Apply the change request to the visible text, keeping the old one for "Rückgängig". */
  const revise = async () => {
    const task = activeTask;
    const forMeeting = meetingId;
    const before = results[task]?.markdown;
    const wish = message.trim();
    if (!before || !wish) return;
    setRevising(true);
    try {
      const transcript = await fetchTranscriptText(forMeeting);
      const markdown = (await runDiktatTask('ueberarbeiten', buildRevisionText(before, wish, transcript), getLang())).trim();
      if (meetingRef.current !== forMeeting) return;
      if (!markdown) throw new Error(t("Die KI hat keinen Text geliefert."));
      setResults((prev) => ({ ...prev, [task]: { markdown, updatedAt: new Date().toISOString() } }));
      setPrevious({ task, markdown: before });
      setMessage('');
      try {
        await persist(forMeeting, task, markdown);
      } catch (error) {
        toast.warning(t("Geändert, aber nicht gespeichert"), { description: errorMessage(error, '') || undefined });
      }
      toast.success(t("{0} wurde geändert.", STORED_TITLES[task]));
    } catch (error) {
      toast.error(t("Änderung nicht möglich"), {
        description: errorMessage(error, FALLBACK_OFFLINE_MESSAGE),
        duration: 10000,
      });
    } finally {
      setRevising(false);
    }
  };

  const undoRevision = async () => {
    if (!previous) return;
    const { task, markdown } = previous;
    setResults((prev) => ({ ...prev, [task]: { markdown, updatedAt: new Date().toISOString() } }));
    setActiveTask(task);
    setPrevious(null);
    try {
      await persist(meetingId, task, markdown);
      toast.success(t("Vorherige Fassung wiederhergestellt."));
    } catch (error) {
      toast.error(t("Speichern nicht möglich"), { description: errorMessage(error, '') || undefined });
    }
  };

  const sendMessage = () => {
    if (!message.trim() || busy || revising || editing) return;
    if (activeTask !== 'transkript' && results[activeTask]?.markdown) void revise();
    else void generate('zusammenfassung', message);
  };

  // Keep the visible tab on a task that has a result.
  useEffect(() => {
    if (!results[activeTask]?.markdown) {
      const other = STORED_TASKS.find((t) => results[t]?.markdown);
      if (other) setActiveTask(other);
    }
  }, [results, activeTask]);

  const current = results[activeTask];

  const startEdit = () => {
    setDraft(current?.markdown ?? '');
    setEditing(true);
  };

  const saveEdit = async () => {
    const markdown = draft;
    setSaving(true);
    try {
      await persist(meetingId, activeTask, markdown);
      setResults((prev) => {
        const next = { ...prev };
        if (markdown.trim()) next[activeTask] = { markdown, updatedAt: new Date().toISOString() };
        else delete next[activeTask];
        return next;
      });
      setEditing(false);
      toast.success(t("Änderungen gespeichert."));
    } catch (error) {
      toast.error(t("Speichern nicht möglich"), { description: errorMessage(error, '') || undefined });
    } finally {
      setSaving(false);
    }
  };

  // Exports use the text currently on screen (including unsaved edits).
  const exportMarkdown = editing ? draft : current?.markdown ?? '';

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(markdownToPlainText(exportMarkdown));
      toast.success(t("In die Zwischenablage kopiert."));
    } catch {
      toast.error(t("Kopieren nicht möglich."));
    }
  };

  const baseName = [STORED_TITLES[activeTask], meetingTitle?.trim(), isoDay(meetingDate)]
    .filter(Boolean)
    .join(' ');

  const exportFile = async (kind: 'docx' | 'txt') => {
    if (!exportMarkdown.trim()) return;
    setExporting(kind);
    try {
      let bytes: Uint8Array;
      if (kind === 'docx') {
        const { buildDocxBytes } = await import('@/lib/diktat/docx-export');
        bytes = await buildDocxBytes({
          title: STORED_TITLES[activeTask],
          meetingTitle,
          date: meetingDate,
          markdown: exportMarkdown,
        });
      } else {
        bytes = new TextEncoder().encode(markdownToPlainText(exportMarkdown).replace(/\n/g, '\r\n'));
      }
      if (await saveExport(baseName, kind, bytes)) {
        toast.success(kind === 'docx' ? t("Word-Datei gespeichert.") : t("Textdatei gespeichert."));
      }
    } catch (error) {
      toast.error(t("Datei konnte nicht gespeichert werden"), {
        description: errorMessage(error, '') || undefined,
      });
    } finally {
      setExporting(null);
    }
  };

  const busy = runningTask !== null || revising;
  const hasAnyResult = STORED_TASKS.some((t) => results[t]?.markdown);

  return (
    <section
      aria-label={t("Zusammenfassung und Protokoll")}
      className="mx-4 mt-4 rounded-lg border border-gray-200 bg-white"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-gray-200 px-4 py-3">
        <div className="min-w-0">
          <h2 className="text-base font-semibold text-gray-900">{t("KI-Texte zur Besprechung")}</h2>
          <p className="text-xs text-gray-500">{t("Erstellt von Ihrer KI. Bitte prüfen Sie den Text vor der Weitergabe.")}</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {SUMMARY_TASKS.map((task) => (
            <Button
              key={task}
              size="sm"
              variant="outline"
              disabled={!hasTranscript || busy || editing}
              onClick={() => requestGenerate(task)}
              title={
                !hasTranscript
                  ? t("Kein Transkript vorhanden")
                  : t("{0} mit Ihrer KI erstellen", TASK_TITLES[task])
              }
            >
              {runningTask === task ? (
                <Loader2 className="animate-spin" />
              ) : task === 'protokoll' ? (
                <ListChecks />
              ) : (
                <FileText />
              )}
              <span>{results[task] ? t("{0} neu erstellen", TASK_TITLES[task]) : t("{0} erstellen", TASK_TITLES[task])}</span>
            </Button>
          ))}
          <div className="flex items-center gap-1 rounded-md border border-gray-200 pl-2">
            <label htmlFor="diktat-transcript-style" className="sr-only">
              {t("Art der Verbesserung")}
            </label>
            <select
              id="diktat-transcript-style"
              value={transcriptStyle}
              onChange={(e) => setTranscriptStyle(e.target.value as TranscriptStyle)}
              disabled={busy || editing}
              className="bg-transparent text-sm text-gray-700 focus:outline-none"
              title={t("Wörtlich: nur Satzzeichen und Füllwörter, Dialekt bleibt. Hochdeutsch: in gutes Hochdeutsch übertragen, Sinn bleibt gleich.")}
            >
              <option value="woertlich">{t("Wörtlich")}</option>
              <option value="hochdeutsch">{t("Hochdeutsch")}</option>
            </select>
            <Button
              size="sm"
              variant="ghost"
              disabled={!hasTranscript || busy || editing}
              onClick={() => requestGenerate('transkript')}
              title={
                !hasTranscript
                  ? t("Kein Transkript vorhanden")
                  : t("Zweite, mit KI verbesserte Fassung des Transkripts erstellen. Das Original bleibt unverändert.")
              }
            >
              {runningTask === 'transkript' ? <Loader2 className="animate-spin" /> : <SpellCheck />}
              <span>{results.transkript ? t("Transkript neu verbessern") : t("Transkript mit KI verbessern")}</span>
            </Button>
          </div>
        </div>
      </div>

      {busy && (
        <div className="flex items-center gap-2 px-4 py-3 text-sm text-gray-600" role="status" aria-live="polite">
          <Loader2 className="h-4 w-4 animate-spin" />
          <span>{progressLabel || t("{0} wird erstellt …", STORED_TITLES[runningTask!])}</span>
        </div>
      )}

      {hasAnyResult && (
        <div className="px-4 pb-4 pt-3">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
            <div role="tablist" aria-label={t("Text auswählen")} className="inline-flex rounded-md bg-gray-100 p-1">
              {STORED_TASKS.filter((t) => results[t]?.markdown).map((task) => (
                <button
                  key={task}
                  role="tab"
                  type="button"
                  aria-selected={activeTask === task}
                  disabled={editing}
                  onClick={() => setActiveTask(task)}
                  className={`rounded px-3 py-1 text-sm ${
                    activeTask === task ? 'bg-white font-medium text-gray-900 shadow-sm' : 'text-gray-600 hover:text-gray-900'
                  }`}
                >
                  {STORED_TITLES[task]}
                </button>
              ))}
            </div>
            {current?.updatedAt && !editing && (
              <span className="text-xs text-gray-500">{t("Stand:")} {formatUpdated(current.updatedAt)}</span>
            )}
          </div>

          {current?.markdown ? (
            <>
              {editing ? (
                <div className="space-y-2">
                  <label htmlFor="diktat-ai-editor" className="text-sm text-gray-600">
                    {t("Text bearbeiten (Markdown: # Überschrift, - Aufzählung, **fett**)")}
                  </label>
                  <Textarea
                    id="diktat-ai-editor"
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                    className="min-h-[360px] font-mono text-sm"
                    spellCheck
                    lang="de"
                  />
                </div>
              ) : (
                <div className="max-h-[60vh] overflow-y-auto rounded-md border border-gray-100 bg-gray-50/50 p-4 prose prose-sm max-w-none">
                  <ReactMarkdown remarkPlugins={[remarkGfm]}>{current.markdown}</ReactMarkdown>
                </div>
              )}

              <div className="mt-3 flex flex-wrap items-center gap-2">
                {editing ? (
                  <>
                    <Button size="sm" onClick={saveEdit} disabled={saving}>
                      {saving ? <Loader2 className="animate-spin" /> : <Check />}
                      {t("Speichern")}
                    </Button>
                    <Button size="sm" variant="outline" onClick={() => setEditing(false)} disabled={saving}>
                      <X />
                      {t("Abbrechen")}
                    </Button>
                  </>
                ) : (
                  <Button size="sm" variant="outline" onClick={startEdit} disabled={busy}>
                    <Pencil />
                    {t("Bearbeiten")}
                  </Button>
                )}
                <Button size="sm" variant="outline" onClick={copy}>
                  <Copy />
                  {t("Kopieren")}
                </Button>
                <Button size="sm" variant="outline" onClick={() => exportFile('docx')} disabled={exporting !== null}>
                  {exporting === 'docx' ? <Loader2 className="animate-spin" /> : <FileDown />}
                  {t("Als Word speichern (.docx)")}
                </Button>
                <Button size="sm" variant="outline" onClick={() => exportFile('txt')} disabled={exporting !== null}>
                  {exporting === 'txt' ? <Loader2 className="animate-spin" /> : <FileText />}
                  {t("Als Text speichern")}
                </Button>
              </div>
            </>
          ) : null}
        </div>
      )}

      {hasTranscript && !editing && activeTask === 'transkript' && current?.markdown && (
        <p className="border-t border-gray-100 px-4 py-3 text-xs text-gray-500">
          {t("Dies ist eine zweite Fassung. Das Original-Transkript bleibt unverändert. Änderungen hier mit „Bearbeiten“.")}
        </p>
      )}

      {hasTranscript && !editing && !(activeTask === 'transkript' && current?.markdown) && (
        <div className="border-t border-gray-100 px-4 py-3">
          <label htmlFor="diktat-ai-message" className="mb-1 block text-sm font-medium text-gray-900">
            {current?.markdown ? t("Nachricht an die KI: {0} ändern oder ergänzen", STORED_TITLES[activeTask]) : t("Hinweise für die KI")}
          </label>
          <div className="flex items-end gap-2">
            <Textarea
              id="diktat-ai-message"
              value={message}
              onChange={(e) => setMessage(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  sendMessage();
                }
              }}
              placeholder={
                current?.markdown
                  ? t("z. B. „Die Leitung hat Frau Müller.“ oder „Bitte kürzer, höchstens 5 Punkte.“")
                  : t("z. B. Thema, Ziel oder Beteiligte der Besprechung")
              }
              disabled={busy}
              className="min-h-[60px] text-sm"
              spellCheck
              lang="de"
            />
            <Button
              size="sm"
              onClick={sendMessage}
              disabled={busy || !message.trim()}
              title={current?.markdown ? t("Änderung senden") : t("Zusammenfassung mit diesen Hinweisen erstellen")}
            >
              {revising ? <Loader2 className="animate-spin" /> : <Send />}
              {t("Senden")}
            </Button>
          </div>
          <div className="mt-1 flex flex-wrap items-center justify-between gap-2">
            <p className="text-xs text-gray-500">
              {t("Enter = senden, Umschalt+Enter = neue Zeile.")}
              {current?.markdown
                ? t(" Der Rest des Textes bleibt, wie er ist.")
                : t(" Die Hinweise werden auch beim Erstellen über die Schaltflächen oben berücksichtigt.")}
            </p>
            {previous && previous.task === activeTask && !busy && (
              <Button size="sm" variant="ghost" onClick={undoRevision}>
                <Undo2 />
                {t("Rückgängig")}
              </Button>
            )}
          </div>
        </div>
      )}

      {!hasAnyResult && !busy && (
        <p className="px-4 py-3 text-sm text-gray-500">
          {hasTranscript
            ? t("Noch keine Zusammenfassung und kein Protokoll. Wählen Sie oben, was erstellt werden soll.")
            : t("Sobald ein Transkript vorhanden ist, können Sie hier eine Zusammenfassung oder ein Protokoll erstellen.")}
        </p>
      )}

      <Dialog open={confirmTask !== null} onOpenChange={(open) => { if (!open) setConfirmTask(null); }}>
        <DialogContent className="sm:max-w-[480px]">
          <DialogHeader>
            <DialogTitle>{confirmTask ? t("{0} neu erstellen?", STORED_TITLES[confirmTask]) : ''}</DialogTitle>
            <DialogDescription>
              {t("Der bisherige Text wird ersetzt. Eigene Änderungen daran gehen verloren.")}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter className="gap-2">
            <Button variant="outline" onClick={() => setConfirmTask(null)}>
              {t("Abbrechen")}
            </Button>
            <Button
              onClick={() => {
                const task = confirmTask;
                setConfirmTask(null);
                if (task === 'transkript') void improve();
                else if (task) void generate(task, message);
              }}
            >
              {t("Neu erstellen")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}
