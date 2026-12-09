'use client';

import { t } from '@/i18n';
/**
 * MicrophoneCard – choose the microphone used for dictation AND meetings
 * (recording preference `preferred_mic_device`) and test it with a live level
 * meter. Many PCs have several inputs (built-in array, headset jack, webcam);
 * when the wrong one is the Windows default, nothing is recognised, so the
 * test shows all microphones at once and the user picks the one that moves.
 */

import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Check, Mic, RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { useConfig } from '@/contexts/ConfigContext';
import { AudioDevice, deviceLabel, fetchAudioDevices } from '@/lib/audioDevices';
import type { RecordingPreferences } from '@/components/RecordingSettings';

interface LevelData {
  device_name: string;
  rms_level: number;
  peak_level: number;
  is_active: boolean;
}

interface LevelUpdate {
  timestamp: number;
  levels: LevelData[];
}

/** Map a linear level (0..1) to a 0..100 bar width that shows quiet speech. */
function levelPercent(peak: number): number {
  if (peak <= 0.0005) return 0;
  const db = 20 * Math.log10(peak); // -66 dB .. 0 dB
  return Math.max(2, Math.min(100, Math.round(((db + 60) / 60) * 100)));
}

export function MicrophoneCard({ disabled = false }: { disabled?: boolean }) {
  const { setSelectedDevices } = useConfig();
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [prefs, setPrefs] = useState<RecordingPreferences | null>(null);
  const [testing, setTesting] = useState(false);
  const [levels, setLevels] = useState<Record<string, number>>({});
  const [maxLevels, setMaxLevels] = useState<Record<string, number>>({});
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const testingRef = useRef(false);

  const inputs = devices.filter((d) => d.device_type === 'Input');
  const selected = prefs?.preferred_mic_device ?? null;
  const defaultInput = inputs.find((d) => d.is_default);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [list, p] = await Promise.all([
        fetchAudioDevices(),
        invoke<RecordingPreferences>('get_recording_preferences'),
      ]);
      setDevices(list);
      setPrefs(p);
    } catch (e) {
      console.error('[Diktat] Mikrofone konnten nicht geladen werden', e);
      setError(t("Die Mikrofone konnten nicht geladen werden."));
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const stopTest = useCallback(async () => {
    if (!testingRef.current) return;
    testingRef.current = false;
    setTesting(false);
    try {
      await invoke('stop_audio_level_monitoring');
    } catch {
      /* ignore */
    }
  }, []);

  const startTest = useCallback(async () => {
    const names = inputs.map((d) => d.name);
    if (names.length === 0) {
      setError(t("Es wurde kein Mikrofon gefunden."));
      return;
    }
    setLevels({});
    setMaxLevels({});
    try {
      await invoke('start_audio_level_monitoring', { deviceNames: names });
      testingRef.current = true;
      setTesting(true);
    } catch (e) {
      console.error('[Diktat] Pegeltest fehlgeschlagen', e);
      setError(t("Der Mikrofontest konnte nicht gestartet werden."));
    }
  }, [inputs]);

  // Live levels while testing.
  useEffect(() => {
    if (!testing) return;
    let off: (() => void) | undefined;
    let cancelled = false;
    listen<LevelUpdate>('audio-levels', ({ payload }) => {
      const now: Record<string, number> = {};
      for (const l of payload.levels) now[l.device_name] = l.peak_level;
      setLevels(now);
      setMaxLevels((prev) => {
        const next = { ...prev };
        for (const [k, v] of Object.entries(now)) next[k] = Math.max(next[k] ?? 0, v);
        return next;
      });
    }).then((u) => {
      if (cancelled) u();
      else off = u;
    });
    // The backend stops after two minutes; mirror that in the UI.
    const timer = setTimeout(() => stopTest(), 120_000);
    return () => {
      cancelled = true;
      off?.();
      clearTimeout(timer);
    };
  }, [testing, stopTest]);

  // Never keep the microphones open when dictation starts or the page is left.
  useEffect(() => {
    if (disabled) stopTest();
  }, [disabled, stopTest]);
  useEffect(() => () => void stopTest(), [stopTest]);

  const choose = async (micDevice: string | null) => {
    if (!prefs || micDevice === selected) return;
    setSaving(true);
    try {
      const next: RecordingPreferences = {
        ...prefs,
        device_selection_version: [1, prefs.device_selection_version?.[1] ?? 0],
        preferred_mic_device: micDevice,
      };
      await invoke('set_recording_preferences', { preferences: next });
      const saved = await invoke<RecordingPreferences>('get_recording_preferences');
      setPrefs(saved);
      // Keep the meeting start path in sync without an app restart.
      setSelectedDevices({ micDevice: saved.preferred_mic_device, systemDevice: saved.preferred_system_device });
      const label = micDevice ? deviceLabel(inputs.find((d) => d.name === micDevice) ?? { name: micDevice }) : t("Systemstandard");
      toast.success(t("Mikrofon gespeichert"), { description: label });
    } catch (e) {
      console.error('[Diktat] Mikrofon konnte nicht gespeichert werden', e);
      toast.error(t("Das Mikrofon konnte nicht gespeichert werden."));
    } finally {
      setSaving(false);
    }
  };

  const setSystemAudio = async (enabled: boolean) => {
    if (!prefs) return;
    setSaving(true);
    try {
      await invoke('set_recording_preferences', { preferences: { ...prefs, capture_system_audio: enabled } });
      setPrefs(await invoke<RecordingPreferences>('get_recording_preferences'));
      toast.success(enabled ? t("Computerton wird mitgeschrieben.") : t("Nur das Mikrofon wird aufgenommen."));
    } catch (e) {
      console.error('[Diktat] Einstellung Computerton', e);
      toast.error(t("Die Einstellung konnte nicht gespeichert werden."));
    } finally {
      setSaving(false);
    }
  };

  const rows: Array<{ id: string | null; label: string; levelKey: string | null }> = [
    {
      id: null,
      label: t("Systemstandard{0}", defaultInput ? ` (${deviceLabel(defaultInput)})` : ''),
      levelKey: defaultInput?.name ?? null,
    },
    ...inputs.map((d) => ({ id: d.name, label: deviceLabel(d), levelKey: d.name })),
  ];

  const anyHeard = Object.values(maxLevels).some((v) => v >= 0.02);
  const selectedKey = selected ?? defaultInput?.name ?? null;
  const selectedSilent = testing && selectedKey !== null && (maxLevels[selectedKey] ?? 0) < 0.02;

  return (
    <section className="bg-white rounded-xl border border-gray-200 shadow-sm p-6 space-y-4">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-lg font-semibold text-gray-900">{t("Mikrofon")}</h2>
        <Button variant="ghost" size="sm" onClick={load} disabled={testing} title={t("Liste aktualisieren")}>
          <RefreshCw className="w-4 h-4" />
        </Button>
      </div>
      <p className="text-sm text-gray-600">
        {t("Gilt für Diktieren und Besprechungen. Klicken Sie auf „Mikrofone testen“ und sprechen Sie: Das richtige Mikrofon ist das, dessen Balken sich bewegt.")}
      </p>

      <ul className="space-y-2" role="radiogroup" aria-label={t("Mikrofon")}>
        {rows.map((row) => {
          const active = row.id === selected;
          const level = row.levelKey ? levels[row.levelKey] ?? 0 : 0;
          return (
            <li key={row.id ?? 'default'}>
              <button
                role="radio"
                aria-checked={active}
                disabled={disabled || saving || !prefs}
                onClick={() => choose(row.id)}
                className={`w-full text-left rounded-lg border px-4 py-2 transition-colors ${
                  active ? 'border-blue-600 bg-blue-50' : 'border-gray-200 hover:bg-gray-50'
                }`}
              >
                <div className="flex items-center gap-2">
                  {active ? (
                    <Check className="w-4 h-4 text-blue-700 shrink-0" />
                  ) : (
                    <Mic className="w-4 h-4 text-gray-400 shrink-0" />
                  )}
                  <span className={`text-sm ${active ? 'font-medium text-gray-900' : 'text-gray-800'}`}>
                    {row.label}
                  </span>
                </div>
                {testing && row.levelKey && (
                  <div className="mt-2 h-2 w-full rounded bg-gray-100 overflow-hidden" aria-hidden="true">
                    <div
                      className={`h-full transition-[width] duration-100 ${level >= 0.02 ? 'bg-green-500' : 'bg-gray-300'}`}
                      style={{ width: `${levelPercent(level)}%` }}
                    />
                  </div>
                )}
              </button>
            </li>
          );
        })}
      </ul>

      <div className="flex flex-wrap items-center gap-3">
        {testing ? (
          <Button variant="outline" size="sm" onClick={stopTest}>
            {t("Test beenden")}
          </Button>
        ) : (
          <Button variant="outline" size="sm" onClick={startTest} disabled={disabled || inputs.length === 0}>
            <Mic className="w-4 h-4 mr-1" />
            {t("Mikrofone testen")}
          </Button>
        )}
        {testing && !anyHeard && (
          <span className="text-sm text-gray-600" aria-live="polite">
            {t("Bitte sprechen Sie jetzt …")}
          </span>
        )}
      </div>

      <div className="flex items-start justify-between gap-4 border-t border-gray-100 pt-4">
        <div>
          <label htmlFor="capture-system-audio" className="text-sm font-medium text-gray-900">
            {t("Computerton bei Besprechungen mitschreiben")}
          </label>
          <p className="text-sm text-gray-600">
            {t("Nur für Online-Besprechungen (Teams, Zoom): Dann wird auch erkannt, was die anderen Teilnehmenden sagen. Bei Besprechungen im Raum ausgeschaltet lassen.")}
          </p>
        </div>
        <Switch
          id="capture-system-audio"
          checked={!!prefs?.capture_system_audio}
          disabled={disabled || saving || !prefs}
          onCheckedChange={(v) => setSystemAudio(v)}
        />
      </div>

      {selectedSilent && anyHeard && (
        <div className="rounded-md bg-amber-50 border border-amber-200 px-3 py-2 text-sm text-amber-900" aria-live="polite">
          {t("Das gewählte Mikrofon empfängt nichts, ein anderes schon. Bitte wählen Sie das Mikrofon mit dem grünen Balken.")}
        </div>
      )}
      {testing && !anyHeard && Object.keys(maxLevels).length > 0 && (
        <p className="text-xs text-gray-500">
          {t("Bewegt sich kein Balken? Prüfen Sie, ob das Mikrofon stummgeschaltet ist, und in Windows unter Einstellungen → Datenschutz → Mikrofon, ob Desktop-Apps darauf zugreifen dürfen.")}
        </p>
      )}
      {error && <p className="text-sm text-red-700">{error}</p>}
    </section>
  );
}
