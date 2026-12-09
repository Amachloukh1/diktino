"use client";

import { t } from '@/i18n';
/**
 * Diktino: participants of one meeting. Speaker names are only taken
 * from this list, so the program does not invent names from the conversation.
 * Stored per meeting only.
 */
import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Loader2, Users } from 'lucide-react';
import { PARTICIPANTS_DATALIST_ID } from '@/components/VirtualizedTranscriptView';

export function parseParticipants(text: string): string[] {
  const seen = new Set<string>();
  const names: string[] = [];
  for (const part of text.split(/[,;\n]/)) {
    const name = part.replace(/\s+/g, ' ').trim();
    const key = name.toLowerCase();
    if (!name || seen.has(key)) continue;
    seen.add(key);
    names.push(name);
  }
  return names;
}

interface ParticipantsEditorProps {
  meetingId: string;
  /** Called with the saved list (also after the first load). */
  onChange?: (names: string[]) => void;
}

export function ParticipantsEditor({ meetingId, onChange }: ParticipantsEditorProps) {
  const [saved, setSaved] = useState<string[]>([]);
  const [text, setText] = useState('');
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    invoke<string[]>('diktat_get_participants', { meetingId })
      .then((names) => {
        if (!active) return;
        setSaved(names);
        setText(names.join(', '));
        onChange?.(names);
      })
      .catch(() => {
        if (!active) return;
        setSaved([]);
        setText('');
      });
    return () => {
      active = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [meetingId]);

  const dirty = parseParticipants(text).join('\n') !== saved.join('\n');

  const save = async () => {
    setSaving(true);
    try {
      const names = await invoke<string[]>('diktat_set_participants', {
        meetingId,
        names: parseParticipants(text),
      });
      setSaved(names);
      setText(names.join(', '));
      onChange?.(names);
      toast.success(
        names.length
          ? t("Teilnehmende gespeichert. Namen werden nur noch aus dieser Liste vergeben.")
          : t("Liste geleert.")
      );
    } catch (e) {
      toast.error(typeof e === 'string' ? e : t("Die Teilnehmenden konnten nicht gespeichert werden."));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mt-3 flex items-center gap-2">
      <Users className="h-4 w-4 shrink-0 text-gray-500" aria-hidden />
      <input
        aria-label={t("Teilnehmende")}
        className="min-w-0 flex-1 rounded-md border border-gray-200 px-2 py-1 text-sm focus:border-blue-500 focus:outline-none focus:ring-1 focus:ring-blue-500"
        placeholder={t("Teilnehmende, z. B. Frau Weber, Herr Kai")}
        title={t("Namen mit Komma trennen. Sprecher bekommen nur Namen aus dieser Liste.")}
        value={text}
        maxLength={2000}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && dirty && !saving) void save();
        }}
      />
      <Button size="sm" variant="outline" onClick={() => void save()} disabled={!dirty || saving}>
        {saving ? <Loader2 className="animate-spin" /> : null}
        {t("Speichern")}
      </Button>
      <datalist id={PARTICIPANTS_DATALIST_ID}>
        {saved.map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
    </div>
  );
}
