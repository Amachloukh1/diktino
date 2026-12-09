'use client';

import { t, tKeys, getLocale } from '@/i18n';
/**
 * DictationPanel – "Diktieren" settings and test page.
 *
 * The dictation itself runs natively (src-tauri/src/dictation): a global
 * hotkey records the microphone, transcribes locally with the meeting engine
 * and pastes the text into the focused application. This page shows the
 * status, lets the user change hotkey/mode/options and lists the last texts
 * (kept in memory only).
 */

import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { ArrowLeft, Check, Copy, Keyboard, Mic, Loader2 } from 'lucide-react';
import { useRouter } from 'next/navigation';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import {
  ActivationMode,
  ImproveStyle,
  DICTATION_EVENTS,
  DictationHistoryEntry,
  DictationPhase,
  DictationSettings,
  DictationStatus,
  HOTKEY_PRESETS,
  heldModifiersLabel,
  hotkeyFromKeyboardEvent,
} from './types';
import { MicrophoneCard } from './MicrophoneCard';

const DEFAULT_HOTKEY = 'Ctrl+Shift+Space';

const PHASE_TEXT: Record<DictationPhase, string> = {
  idle: t("Bereit"),
  recording: t("Aufnahme läuft …"),
  processing: t("Wird erkannt …"),
};

function formatTime(iso: string): string {
  try {
    return new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
  } catch {
    return '';
  }
}

export function DictationPanel() {
  const router = useRouter();
  const [status, setStatus] = useState<DictationStatus | null>(null);
  const [history, setHistory] = useState<DictationHistoryEntry[]>([]);
  const [capturing, setCapturing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [testText, setTestText] = useState('');
  const capturingRef = useRef(false);
  const captureBoxRef = useRef<HTMLDivElement | null>(null);
  // Live feedback while capturing: held modifiers, and why a combination was refused.
  const [captureHint, setCaptureHint] = useState<string | null>(null);
  const [captureError, setCaptureError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [s, h] = await Promise.all([
        invoke<DictationStatus>('dictation_get_status'),
        invoke<DictationHistoryEntry[]>('dictation_get_history'),
      ]);
      setStatus(s);
      setHistory(h);
    } catch (e) {
      console.error('[Diktat] Status konnte nicht geladen werden', e);
    }
  }, []);

  useEffect(() => {
    refresh();
    let cancelled = false;
    const offs: Array<() => void> = [];
    (async () => {
      const offState = await listen<DictationPhase>(DICTATION_EVENTS.state, ({ payload }) => {
        setStatus((prev) => (prev ? { ...prev, phase: payload } : prev));
      });
      const offResult = await listen<DictationHistoryEntry>(DICTATION_EVENTS.result, ({ payload }) => {
        setHistory((prev) => [payload, ...prev.filter((h) => h.id !== payload.id)].slice(0, 5));
      });
      if (cancelled) {
        offState();
        offResult();
      } else {
        offs.push(offState, offResult);
      }
    })();
    return () => {
      cancelled = true;
      offs.forEach((o) => o());
    };
  }, [refresh]);

  const save = useCallback(
    async (patch: Partial<DictationSettings>) => {
      if (!status) return false;
      setSaving(true);
      try {
        const next = await invoke<DictationStatus>('dictation_update_settings', {
          settings: { ...status.settings, ...patch },
        });
        setStatus(next);
        return true;
      } catch (e) {
        toast.error(typeof e === 'string' ? e : t("Die Einstellung konnte nicht gespeichert werden."));
        refresh();
        return false;
      } finally {
        setSaving(false);
      }
    },
    [status, refresh],
  );

  const stopCapture = useCallback(async () => {
    capturingRef.current = false;
    setCapturing(false);
    setCaptureHint(null);
    setCaptureError(null);
    try {
      const s = await invoke<DictationStatus>('dictation_pause_hotkey', { paused: false });
      setStatus(s);
    } catch (e) {
      toast.error(typeof e === 'string' ? e : t("Die Tastenkombination konnte nicht aktiviert werden."));
      refresh();
    }
  }, [refresh]);

  const startCapture = useCallback(async () => {
    try {
      await invoke('dictation_pause_hotkey', { paused: true });
    } catch {
      /* the hotkey may not be registered; capturing still works */
    }
    capturingRef.current = true;
    setCaptureHint(null);
    setCaptureError(null);
    setCapturing(true);
  }, []);

  // Give the capture box keyboard focus so key events reach this window even
  // when the button that started the capture was unmounted.
  useEffect(() => {
    if (capturing) captureBoxRef.current?.focus();
  }, [capturing]);

  useEffect(() => {
    if (!capturing) return;
    let busy = false;
    const onKeyDown = async (e: KeyboardEvent) => {
      if (!capturingRef.current) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat || busy) return;
      if (e.code === 'Escape' && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
        await stopCapture();
        return;
      }
      const combo = hotkeyFromKeyboardEvent(e);
      if (!combo) {
        const held = heldModifiersLabel(e);
        setCaptureHint(
          held
            ? t("{0} + … – bitte jetzt zusätzlich eine Taste drücken (z. B. Leertaste, D oder F9).", held)
            : t("Diese Taste wird nicht unterstützt. Bitte eine andere wählen."),
        );
        return;
      }
      busy = true;
      try {
        try {
          await invoke('dictation_check_hotkey', { hotkey: combo });
        } catch (err) {
          setCaptureError(typeof err === 'string' ? err : t("Diese Tastenkombination ist nicht möglich."));
          setCaptureHint(null);
          return; // keep capturing, let the user try another one
        }
        capturingRef.current = false;
        setCapturing(false);
        setCaptureHint(null);
        setCaptureError(null);
        const ok = await save({ hotkey: combo });
        if (ok) {
          toast.success(t("Neue Tastenkombination gespeichert."));
        } else {
          await stopCapture();
        }
      } finally {
        busy = false;
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [capturing, save, stopCapture]);

  // Never leave the hotkey paused when leaving the page mid-capture.
  useEffect(() => {
    return () => {
      if (capturingRef.current) {
        invoke('dictation_pause_hotkey', { paused: false }).catch(() => {});
      }
    };
  }, []);

  const copy = async (entry: DictationHistoryEntry) => {
    try {
      await navigator.clipboard.writeText(entry.text);
      setCopiedId(entry.id);
      setTimeout(() => setCopiedId((id) => (id === entry.id ? null : id)), 1500);
    } catch {
      toast.error(t("Kopieren ist nicht möglich."));
    }
  };

  const settings = status?.settings;
  const phase = status?.phase ?? 'idle';
  const hotkeyLabel = tKeys(status?.hotkeyLabel ?? 'Strg+Umschalt+Leertaste');
  const holdMode = settings?.mode !== 'toggle';

  return (
    <div className="flex flex-col h-screen bg-gray-50 overflow-y-auto">
      <div className="max-w-2xl w-full mx-auto px-6 py-10 space-y-6">
        <button
          onClick={() => router.push('/')}
          className="inline-flex items-center text-sm text-gray-600 hover:text-gray-900"
        >
          <ArrowLeft className="w-4 h-4 mr-1" />
          {t("Zurück zur Startseite")}
        </button>

        {/* Status */}
        <section className="bg-white rounded-xl border border-gray-200 shadow-sm p-6 space-y-4">
          <div className="flex items-center gap-4">
            <div
              className={`w-14 h-14 rounded-full flex items-center justify-center ${
                phase === 'recording' ? 'bg-red-50' : 'bg-blue-50'
              }`}
            >
              {phase === 'processing' ? (
                <Loader2 className="w-7 h-7 text-blue-700 animate-spin" />
              ) : (
                <Mic className={`w-7 h-7 ${phase === 'recording' ? 'text-red-600' : 'text-blue-700'}`} />
              )}
            </div>
            <div>
              <h1 className="text-2xl font-semibold text-gray-900">{t("Diktieren")}</h1>
              <p className="text-gray-600" aria-live="polite">
                {t("Status:")} <span className="font-medium text-gray-900">{PHASE_TEXT[phase]}</span>
              </p>
            </div>
          </div>
          <p className="text-gray-700">
            {holdMode ? (
              <>
                {t("Halten Sie")} <Kbd>{hotkeyLabel}</Kbd> {t("gedrückt und sprechen Sie. Wenn Sie loslassen, wird der Text dort eingefügt, wo der Cursor steht – in jedem Programm.")}
              </>
            ) : (
              <>
                {t("Drücken Sie")} <Kbd>{hotkeyLabel}</Kbd>{t(", sprechen Sie, und drücken Sie die Tasten noch einmal. Der Text wird dort eingefügt, wo der Cursor steht – in jedem Programm.")}
              </>
            )}
          </p>
          <p className="text-sm text-gray-500">
            {t("Die Sprache wird nur auf diesem Gerät erkannt. Die Aufnahme wird nicht gespeichert.")}
          </p>
          {status && !status.hotkeyActive && !capturing && (
            <div className="rounded-md bg-amber-50 border border-amber-200 px-3 py-2 text-sm text-amber-900">
              {status.hotkeyError ?? t("Die Tastenkombination ist derzeit nicht aktiv.")}
            </div>
          )}
        </section>

        <MicrophoneCard disabled={phase !== 'idle'} />

        {/* Settings */}
        <section className="bg-white rounded-xl border border-gray-200 shadow-sm p-6 space-y-6">
          <h2 className="text-lg font-semibold text-gray-900">{t("Einstellungen")}</h2>

          <div className="space-y-2">
            <div className="text-sm font-medium text-gray-900">{t("Tastenkombination")}</div>
            <div className="flex flex-wrap items-center gap-3">
              {capturing ? (
                <div
                  ref={captureBoxRef}
                  tabIndex={0}
                  role="textbox"
                  aria-label={t("Neue Tastenkombination")}
                  className="inline-flex items-center rounded-md border-2 border-blue-500 bg-blue-50 px-3 py-1.5 text-sm text-blue-900 outline-none"
                >
                  {t("Drücken Sie jetzt die gewünschten Tasten … (Esc bricht ab)")}
                </div>
              ) : (
                <Kbd>{hotkeyLabel}</Kbd>
              )}
              {capturing ? (
                <Button variant="outline" size="sm" onClick={stopCapture}>
                  {t("Abbrechen")}
                </Button>
              ) : (
                <Button variant="outline" size="sm" onClick={startCapture} disabled={!status || saving}>
                  <Keyboard className="w-4 h-4 mr-1" />
                  {t("Ändern")}
                </Button>
              )}
              {!capturing && settings && settings.hotkey !== DEFAULT_HOTKEY && (
                <Button variant="ghost" size="sm" onClick={() => save({ hotkey: DEFAULT_HOTKEY })} disabled={saving}>
                  {t('Standard ({0})', tKeys('Strg+Umschalt+Leertaste'))}
                </Button>
              )}
            </div>
            {capturing && (captureError || captureHint) && (
              <p
                className={`text-sm ${captureError ? 'text-red-700' : 'text-gray-600'}`}
                aria-live="polite"
              >
                {captureError ?? captureHint}
              </p>
            )}
            <div className="flex flex-wrap items-center gap-2 pt-1">
              <label htmlFor="dictation-hotkey-preset" className="text-sm text-gray-600">
                {t("Oder aus der Liste wählen:")}
              </label>
              <select
                id="dictation-hotkey-preset"
                className="rounded-md border border-gray-300 bg-white px-2 py-1 text-sm text-gray-900"
                value={HOTKEY_PRESETS.some((p) => p.value === settings?.hotkey) ? settings?.hotkey : ''}
                disabled={!status || saving || capturing}
                onChange={async (e) => {
                  const value = e.target.value;
                  if (!value || value === settings?.hotkey) return;
                  if (await save({ hotkey: value })) toast.success(t("Neue Tastenkombination gespeichert."));
                }}
              >
                <option value="" disabled>
                  {t("Eigene Kombination")}
                </option>
                {HOTKEY_PRESETS.map((p) => (
                  <option key={p.value} value={p.value}>
                    {p.label}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="space-y-2">
            <div className="text-sm font-medium text-gray-900" id="dictation-mode-label">
              {t("Bedienung")}
            </div>
            <div className="flex flex-wrap gap-2" role="radiogroup" aria-labelledby="dictation-mode-label">
              {(
                [
                  ['hold', t("Gedrückt halten"), t("Aufnahme, solange die Tasten gedrückt sind")],
                  ['toggle', t('Umschalten'), t("Einmal drücken zum Starten, nochmal zum Beenden")],
                ] as Array<[ActivationMode, string, string]>
              ).map(([mode, label, hint]) => {
                const active = (settings?.mode ?? 'hold') === mode;
                return (
                  <button
                    key={mode}
                    role="radio"
                    aria-checked={active}
                    disabled={!status || saving}
                    onClick={() => !active && save({ mode })}
                    className={`text-left rounded-lg border px-4 py-2 transition-colors ${
                      active
                        ? 'border-blue-600 bg-blue-50 text-blue-900'
                        : 'border-gray-200 hover:bg-gray-50 text-gray-800'
                    }`}
                  >
                    <div className="font-medium">{label}</div>
                    <div className="text-xs text-gray-600">{hint}</div>
                  </button>
                );
              })}
            </div>
          </div>

          <OptionRow
            id="dictation-improve"
            label={t("Mit KI verbessern")}
            hint={t("Der Text wird vor dem Einfügen von Ihrer KI (Einstellungen → KI) sprachlich geglättet. Ist die KI nicht erreichbar, wird der unbearbeitete Text eingefügt.")}
            checked={settings?.improveWithAi ?? false}
            disabled={!status || saving}
            onChange={(v) => save({ improveWithAi: v })}
          />
          {settings?.improveWithAi && (
            <div className="space-y-2 pl-4 border-l-2 border-gray-100">
              <div className="text-sm font-medium text-gray-900" id="dictation-style-label">
                {t("Wie soll die KI verbessern?")}
              </div>
              <div className="flex flex-wrap gap-2" role="radiogroup" aria-labelledby="dictation-style-label">
                {(
                  [
                    ['woertlich', t("Wörtlich (empfohlen)"), t("Nur Satzzeichen und „äh“ entfernen. Jedes Wort bleibt, auch Dialekt.")],
                    ['hochdeutsch', t("Hochdeutsch"), t("Grammatik und Dialekt in Hochdeutsch, nur wenn die Bedeutung eindeutig ist.")],
                  ] as Array<[ImproveStyle, string, string]>
                ).map(([style, label, hint]) => {
                  const active = (settings?.improveStyle ?? 'woertlich') === style;
                  return (
                    <button
                      key={style}
                      role="radio"
                      aria-checked={active}
                      disabled={!status || saving}
                      onClick={() => !active && save({ improveStyle: style })}
                      className={`text-left rounded-lg border px-4 py-2 transition-colors ${
                        active
                          ? 'border-blue-600 bg-blue-50 text-blue-900'
                          : 'border-gray-200 hover:bg-gray-50 text-gray-800'
                      }`}
                    >
                      <div className="font-medium">{label}</div>
                      <div className="text-xs text-gray-600">{hint}</div>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
          <OptionRow
            id="dictation-clipboard"
            label={t("Nur in Zwischenablage kopieren")}
            hint={t("Der Text wird nicht automatisch eingefügt. Sie fügen ihn selbst mit Strg+V ein.")}
            checked={settings?.clipboardOnly ?? false}
            disabled={!status || saving}
            onChange={(v) => save({ clipboardOnly: v })}
          />
        </section>

        {/* Test area */}
        <section className="bg-white rounded-xl border border-gray-200 shadow-sm p-6 space-y-3">
          <h2 className="text-lg font-semibold text-gray-900">{t("Ausprobieren")}</h2>
          <p className="text-sm text-gray-600">
            {t("Klicken Sie in das Feld und diktieren Sie mit")} <Kbd>{hotkeyLabel}</Kbd>.
          </p>
          <Textarea
            value={testText}
            onChange={(e) => setTestText(e.target.value)}
            placeholder={t("Hier erscheint Ihr diktierter Text …")}
            className="min-h-[120px] bg-white"
            aria-label={t("Testfeld für das Diktat")}
          />
          {testText && (
            <Button variant="ghost" size="sm" onClick={() => setTestText('')}>
              {t("Feld leeren")}
            </Button>
          )}
        </section>

        {/* History (memory only) */}
        <section className="bg-white rounded-xl border border-gray-200 shadow-sm p-6 space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-lg font-semibold text-gray-900">{t("Letzte Diktate")}</h2>
            {history.length > 0 && (
              <Button
                variant="ghost"
                size="sm"
                onClick={async () => {
                  await invoke('dictation_clear_history').catch(() => {});
                  setHistory([]);
                }}
              >
                {t("Liste leeren")}
              </Button>
            )}
          </div>
          <p className="text-xs text-gray-500">
            {t("Die letzten fünf Texte. Sie werden nicht gespeichert und sind nach dem Beenden der App gelöscht.")}
          </p>
          {history.length === 0 ? (
            <p className="text-sm text-gray-600">{t("Noch keine Diktate.")}</p>
          ) : (
            <ul className="divide-y divide-gray-100">
              {history.map((entry) => (
                <li key={entry.id} className="py-3 flex items-start gap-3">
                  <div className="flex-1 min-w-0">
                    <p className="text-gray-900 whitespace-pre-wrap break-words">{entry.text}</p>
                    <p className="text-xs text-gray-500 mt-1">
                      {formatTime(entry.createdAt)}
                      {entry.improved && t(" · mit KI verbessert")}
                      {entry.delivery === 'clipboard' && t(" · in Zwischenablage")}
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => copy(entry)}
                    aria-label={t("Text kopieren")}
                  >
                    {copiedId === entry.id ? (
                      <>
                        <Check className="w-4 h-4 mr-1" /> {t("Kopiert")}
                      </>
                    ) : (
                      <>
                        <Copy className="w-4 h-4 mr-1" /> {t("Kopieren")}
                      </>
                    )}
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
}

function Kbd({ children }: { children: React.ReactNode }) {
  return (
    <kbd className="inline-block rounded-md border border-gray-300 bg-gray-100 px-2 py-0.5 font-mono text-sm text-gray-900">
      {children}
    </kbd>
  );
}

function OptionRow(props: {
  id: string;
  label: string;
  hint: string;
  checked: boolean;
  disabled: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div className="flex items-start justify-between gap-4">
      <div>
        <label htmlFor={props.id} className="text-sm font-medium text-gray-900 cursor-pointer">
          {props.label}
        </label>
        <p className="text-sm text-gray-600">{props.hint}</p>
      </div>
      <Switch
        id={props.id}
        checked={props.checked}
        disabled={props.disabled}
        onCheckedChange={props.onChange}
        className="mt-1"
      />
    </div>
  );
}

export default DictationPanel;
