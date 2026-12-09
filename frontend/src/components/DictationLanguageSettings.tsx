import { t } from '@/i18n';
import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Globe } from 'lucide-react';
import { toast } from 'sonner';
import { useConfig } from '@/contexts/ConfigContext';
import { LANGUAGES } from '@/constants/languages';
import {
  displayedDictationLanguage,
  pickWhisperModel,
  PARAKEET_DEFAULT_MODEL,
  WHISPER_DICTATION_MODEL,
  WHISPER_DICTATION_MODEL_SIZE_MB,
  WhisperModelLike,
} from '@/lib/diktat/dictation-language';

// "Automatisch" first, then German, then the other languages.
const OPTIONS = [
  { code: 'auto', name: t("Automatisch (schnell, Parakeet)") },
  ...LANGUAGES.filter(l => l.code !== 'auto'),
];

function languageName(code: string): string {
  return OPTIONS.find(o => o.code === code)?.name ?? code;
}

interface DictationLanguageSettingsProps {
  disabled?: boolean;
}

/**
 * Diktino: language for dictation and meetings.
 * "Automatisch" uses Parakeet, which guesses the language per phrase.
 * A fixed language uses the local Whisper model, which honours it.
 */
export function DictationLanguageSettings({ disabled = false }: DictationLanguageSettingsProps) {
  const { selectedLanguage, setSelectedLanguage, transcriptModelConfig, setTranscriptModelConfig } = useConfig();
  const [busy, setBusy] = useState(false);
  const [downloadProgress, setDownloadProgress] = useState<number | null>(null);

  const shown = displayedDictationLanguage(transcriptModelConfig.provider, selectedLanguage);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<{ modelName: string; progress: number }>('model-download-progress', (event) => {
      if (event.payload.modelName === WHISPER_DICTATION_MODEL) {
        setDownloadProgress(event.payload.progress);
      }
    }).then(fn => { unlisten = fn; }).catch(() => {});
    return () => { if (unlisten) unlisten(); };
  }, []);

  const switchEngine = async (provider: 'parakeet' | 'localWhisper', model: string) => {
    await invoke('api_save_transcript_config', { provider, model, apiKey: null });
    setTranscriptModelConfig({ provider, model, apiKey: null });
  };

  const handleChange = async (code: string) => {
    setBusy(true);
    try {
      if (code === 'auto') {
        setSelectedLanguage('auto');
        const model = transcriptModelConfig.provider === 'parakeet' && transcriptModelConfig.model
          ? transcriptModelConfig.model
          : PARAKEET_DEFAULT_MODEL;
        await switchEngine('parakeet', model);
        toast.success(t("Diktiersprache: Automatisch"), {
          description: t("Parakeet erkennt die Sprache selbst."),
        });
        return;
      }

      setSelectedLanguage(code);
      await invoke('whisper_init');
      const models = await invoke<WhisperModelLike[]>('whisper_get_available_models');
      let model = pickWhisperModel(models);

      if (!model) {
        toast.info(t("Sprachmodell wird heruntergeladen"), {
          description: t("Für eine feste Sprache wird einmalig ein Modell geladen (ca. {0} MB).", WHISPER_DICTATION_MODEL_SIZE_MB),
          duration: 6000,
        });
        setDownloadProgress(0);
        await invoke('whisper_download_model', { modelName: WHISPER_DICTATION_MODEL });
        model = WHISPER_DICTATION_MODEL;
      }

      await switchEngine('localWhisper', model);
      toast.success(t("Diktiersprache: {0}", languageName(code)), {
        description: t("Die Spracherkennung schreibt jetzt immer in dieser Sprache."),
      });
    } catch (error) {
      console.error('Failed to set dictation language:', error);
      toast.error(t("Diktiersprache konnte nicht eingestellt werden"), {
        description: error instanceof Error ? error.message : String(error),
        duration: 8000,
      });
    } finally {
      setBusy(false);
      setDownloadProgress(null);
    }
  };

  return (
    <div className="space-y-2">
      <div className="flex items-center gap-2">
        <Globe className="h-4 w-4 text-gray-600" />
        <h4 className="text-sm font-medium text-gray-900">{t("Diktiersprache")}</h4>
      </div>
      <p className="text-xs text-gray-600">
        {t("Gilt für Diktat und Besprechung. Eine feste Sprache ist genauer als die automatische Erkennung.")}
      </p>
      <select
        value={shown}
        onChange={(e) => handleChange(e.target.value)}
        disabled={disabled || busy}
        className="w-full px-3 py-2 text-sm bg-white border border-gray-300 rounded-md shadow-sm focus:outline-none focus:ring-1 focus:ring-blue-500 focus:border-blue-500 disabled:bg-gray-50 disabled:text-gray-500"
      >
        {OPTIONS.map((o) => (
          <option key={o.code} value={o.code}>{o.name}</option>
        ))}
      </select>

      {downloadProgress !== null && (
        <div className="text-xs text-blue-700">
          {t("Sprachmodell wird geladen:")} {downloadProgress} %
          <div className="mt-1 h-1.5 w-full bg-blue-100 rounded">
            <div className="h-1.5 bg-blue-600 rounded" style={{ width: `${downloadProgress}%` }} />
          </div>
        </div>
      )}

      {shown === 'auto' ? (
        <div className="p-2 bg-amber-50 border border-amber-200 rounded text-xs text-amber-800">
          {t("Parakeet erkennt die Sprache bei jedem Satz selbst. Bei kurzen Sätzen kann es sich irren (z. B. Englisch statt Deutsch). Dann bitte eine feste Sprache wählen.")}
        </div>
      ) : (
        <p className="text-xs text-gray-600">
          {t("Es wird immer")} <strong>{languageName(shown)}</strong> {t("geschrieben (lokales Whisper-Modell, etwas langsamer).")}
        </p>
      )}
    </div>
  );
}
