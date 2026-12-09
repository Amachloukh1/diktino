'use client';

/**
 * Settings → AI: the user chooses the AI used for "Improve with AI",
 * summaries and minutes. Every provider is called through the
 * OpenAI-compatible chat API with the user's own key (or none for local AI).
 * The key is stored in the operating system's credential store.
 */
import { useEffect, useMemo, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
const openUrl = (url: string) => invoke('open_external_url', { url });
import { toast } from 'sonner';
import { CheckCircle2, ExternalLink, KeyRound, Loader2, PlugZap, RefreshCw, ShieldCheck } from 'lucide-react';
import { t, tMsg } from '@/i18n';

interface ProviderPreset {
  id: string;
  name: string;
  baseUrl: string;
  defaultModel: string;
  needsKey: boolean;
  keyUrl: string;
  local: boolean;
}

interface AiSettings {
  provider: string;
  baseUrl: string;
  model: string;
  temperature: number | null;
}

interface AiSettingsView {
  settings: AiSettings;
  hasKey: boolean;
  presets: ProviderPreset[];
}

function providerHint(id: string): string {
  switch (id) {
    case 'gemini':
      return t('Kostenloser Schlüssel bei Google AI Studio (mit Tageslimit). Achtung: Im kostenlosen Tarif darf Google die Texte zur Verbesserung seiner Dienste nutzen.');
    case 'openai':
      return t('Kostenpflichtig, Abrechnung nach Nutzung.');
    case 'deepseek':
      return t('Sehr günstig, Abrechnung nach Nutzung. Server in China.');
    case 'openrouter':
      return t('Ein Schlüssel für viele Modelle, auch einige kostenlose.');
    case 'mistral':
      return t('Europäischer Anbieter (Frankreich). Kostenloser Testtarif verfügbar.');
    case 'groq':
      return t('Sehr schnell, kostenloser Tarif mit Limits.');
    case 'ollama':
      return t('Läuft komplett auf Ihrem Computer, kostenlos, nichts verlässt das Gerät. Ollama installieren und ein Modell laden, z. B. „ollama pull llama3.2“.');
    case 'lmstudio':
      return t('Läuft komplett auf Ihrem Computer. In LM Studio ein Modell laden und den lokalen Server starten.');
    case 'custom':
      return t('Jeder Dienst mit OpenAI-kompatibler Schnittstelle (…/v1/chat/completions), z. B. vLLM, LocalAI, Azure, Together.');
    default:
      return '';
  }
}

export function AiSettingsPanel() {
  const [view, setView] = useState<AiSettingsView | null>(null);
  const [provider, setProvider] = useState('none');
  const [baseUrl, setBaseUrl] = useState('');
  const [model, setModel] = useState('');
  const [apiKey, setApiKey] = useState('');
  const [hasKey, setHasKey] = useState(false);
  const [models, setModels] = useState<string[]>([]);
  const [busy, setBusy] = useState<'save' | 'test' | 'models' | null>(null);
  const [testResult, setTestResult] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    invoke<AiSettingsView>('ai_get_settings')
      .then((v) => {
        setView(v);
        setProvider(v.settings.provider || 'none');
        setBaseUrl(v.settings.baseUrl);
        setModel(v.settings.model);
        setHasKey(v.hasKey);
      })
      .catch((e) => toast.error(tMsg(e)));
  }, []);

  const preset = useMemo(() => view?.presets.find((p) => p.id === provider), [view, provider]);

  const chooseProvider = async (id: string) => {
    setProvider(id);
    setApiKey('');
    setModels([]);
    setTestResult(null);
    const p = view?.presets.find((x) => x.id === id);
    if (id === view?.settings.provider) {
      setBaseUrl(view.settings.baseUrl);
      setModel(view.settings.model);
    } else {
      setBaseUrl(p?.baseUrl ?? '');
      setModel(p?.defaultModel ?? '');
    }
    if (id !== 'none') {
      setHasKey(await invoke<boolean>('ai_has_key', { provider: id }).catch(() => false));
    }
  };

  const current = (): AiSettings => ({ provider, baseUrl, model, temperature: null });
  const typedKey = () => (apiKey.trim() ? apiKey.trim() : null);

  const save = async () => {
    setBusy('save');
    try {
      const v = await invoke<AiSettingsView>('ai_save_settings', { settings: current(), apiKey: typedKey() });
      setView(v);
      setHasKey(v.hasKey);
      setApiKey('');
      toast.success(t('KI-Einstellungen gespeichert.'));
    } catch (e) {
      toast.error(tMsg(e));
    } finally {
      setBusy(null);
    }
  };

  const removeKey = async () => {
    setBusy('save');
    try {
      const v = await invoke<AiSettingsView>('ai_save_settings', { settings: current(), apiKey: '' });
      setView(v);
      setHasKey(false);
      toast.success(t('Der API-Schlüssel wurde gelöscht.'));
    } catch (e) {
      toast.error(tMsg(e));
    } finally {
      setBusy(null);
    }
  };

  const test = async () => {
    setBusy('test');
    setTestResult(null);
    try {
      const text = await invoke<string>('ai_test_connection', { settings: current(), apiKey: typedKey() });
      setTestResult({ ok: true, text });
    } catch (e) {
      setTestResult({ ok: false, text: tMsg(e) });
    } finally {
      setBusy(null);
    }
  };

  const loadModels = async () => {
    setBusy('models');
    try {
      const list = await invoke<string[]>('ai_list_models', { settings: current(), apiKey: typedKey() });
      setModels(list);
      if (!list.length) toast.info(t('Keine Modelle gefunden.'));
      else if (!model) setModel(list[0]);
    } catch (e) {
      toast.error(tMsg(e));
    } finally {
      setBusy(null);
    }
  };

  if (!view) {
    return <div className="p-6 text-sm text-gray-600">{t('Einstellungen werden geladen …')}</div>;
  }

  const inputClass =
    'w-full rounded-md border border-gray-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500';

  return (
    <div className="space-y-6">
      <div className="bg-white rounded-lg border border-gray-200 p-6 shadow-sm space-y-4">
        <div>
          <h3 className="text-lg font-semibold text-gray-900 mb-1">{t('KI-Anbieter')}</h3>
          <p className="text-sm text-gray-600">
            {t('Die KI wird für „Mit KI verbessern“, Zusammenfassungen und Protokolle genutzt. Die Spracherkennung läuft immer auf diesem Gerät.')}
          </p>
        </div>

        <div className="grid grid-cols-2 md:grid-cols-3 gap-2">
          <button
            type="button"
            onClick={() => chooseProvider('none')}
            className={`rounded-lg border p-3 text-left text-sm transition-colors ${
              provider === 'none' ? 'border-blue-500 bg-blue-50' : 'border-gray-200 hover:bg-gray-50'
            }`}
          >
            <div className="font-medium">{t('Keine KI')}</div>
            <div className="text-xs text-gray-500">{t('Nur Spracherkennung')}</div>
          </button>
          {view.presets.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => chooseProvider(p.id)}
              className={`rounded-lg border p-3 text-left text-sm transition-colors ${
                provider === p.id ? 'border-blue-500 bg-blue-50' : 'border-gray-200 hover:bg-gray-50'
              }`}
            >
              <div className="font-medium">{p.id === 'custom' ? t('Andere (OpenAI-kompatibel)') : p.name}</div>
              <div className="text-xs text-gray-500">
                {p.local ? t('Lokal, kostenlos') : p.id === 'gemini' ? t('Kostenloser Tarif') : t('Eigener API-Schlüssel')}
              </div>
            </button>
          ))}
        </div>

        {provider !== 'none' && (
          <div className="space-y-4 pt-2">
            <p className="text-sm text-gray-700 bg-gray-50 rounded-md p-3">{providerHint(provider)}</p>

            <div className="space-y-1">
              <label className="text-sm font-medium text-gray-800" htmlFor="ai-base-url">
                {t('Adresse (Base URL)')}
              </label>
              <input
                id="ai-base-url"
                className={inputClass}
                value={baseUrl}
                onChange={(e) => setBaseUrl(e.target.value)}
                placeholder="https://…/v1"
                spellCheck={false}
              />
            </div>

            <div className="space-y-1">
              <label className="text-sm font-medium text-gray-800 flex items-center gap-2" htmlFor="ai-key">
                <KeyRound className="w-4 h-4" /> {t('API-Schlüssel')}
                {!preset?.needsKey && <span className="text-xs font-normal text-gray-500">({t('optional')})</span>}
              </label>
              <input
                id="ai-key"
                type="password"
                autoComplete="off"
                className={inputClass}
                value={apiKey}
                onChange={(e) => setApiKey(e.target.value)}
                placeholder={hasKey ? t('Gespeichert – leer lassen, um ihn zu behalten') : t('Schlüssel hier einfügen')}
                spellCheck={false}
              />
              <div className="flex flex-wrap items-center gap-3 text-xs text-gray-600">
                {hasKey && (
                  <span className="flex items-center gap-1 text-green-700">
                    <ShieldCheck className="w-3.5 h-3.5" /> {t('Sicher im Schlüsselbund des Systems gespeichert')}
                  </span>
                )}
                {hasKey && (
                  <button type="button" className="underline" onClick={removeKey} disabled={busy !== null}>
                    {t('Schlüssel löschen')}
                  </button>
                )}
                {preset?.keyUrl && (
                  <button
                    type="button"
                    className="flex items-center gap-1 text-blue-700 underline"
                    onClick={() => openUrl(preset.keyUrl).catch(() => undefined)}
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                    {preset.local ? t('Herunterladen') : t('Schlüssel erstellen')}
                  </button>
                )}
              </div>
            </div>

            <div className="space-y-1">
              <label className="text-sm font-medium text-gray-800" htmlFor="ai-model">
                {t('Modell')}
              </label>
              <div className="flex gap-2">
                <input
                  id="ai-model"
                  className={inputClass}
                  value={model}
                  onChange={(e) => setModel(e.target.value)}
                  list="ai-model-list"
                  placeholder={t('z. B. {0}', preset?.defaultModel || 'llama3.2')}
                  spellCheck={false}
                />
                <datalist id="ai-model-list">
                  {models.map((m) => (
                    <option key={m} value={m} />
                  ))}
                </datalist>
                <button
                  type="button"
                  onClick={loadModels}
                  disabled={busy !== null || !baseUrl}
                  className="flex items-center gap-1 whitespace-nowrap rounded-md border border-gray-300 px-3 text-sm hover:bg-gray-50 disabled:opacity-50"
                >
                  {busy === 'models' ? <Loader2 className="w-4 h-4 animate-spin" /> : <RefreshCw className="w-4 h-4" />}
                  {t('Modelle laden')}
                </button>
              </div>
              {models.length > 0 && (
                <select
                  className={inputClass}
                  value={models.includes(model) ? model : ''}
                  onChange={(e) => setModel(e.target.value)}
                >
                  <option value="" disabled>
                    {t('Modell aus der Liste wählen ({0})', models.length)}
                  </option>
                  {models.map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              )}
            </div>

            {testResult && (
              <div
                className={`rounded-md p-3 text-sm ${
                  testResult.ok ? 'bg-green-50 text-green-800' : 'bg-red-50 text-red-800'
                }`}
              >
                {testResult.ok && <CheckCircle2 className="inline w-4 h-4 mr-1" />}
                {testResult.text}
              </div>
            )}
          </div>
        )}

        <div className="flex flex-wrap gap-2 pt-2">
          {provider !== 'none' && (
            <button
              type="button"
              onClick={test}
              disabled={busy !== null || !baseUrl || !model}
              className="flex items-center gap-2 rounded-md border border-gray-300 px-4 py-2 text-sm hover:bg-gray-50 disabled:opacity-50"
            >
              {busy === 'test' ? <Loader2 className="w-4 h-4 animate-spin" /> : <PlugZap className="w-4 h-4" />}
              {t('Verbindung testen')}
            </button>
          )}
          <button
            type="button"
            onClick={save}
            disabled={busy !== null}
            className="flex items-center gap-2 rounded-md bg-blue-600 px-4 py-2 text-sm font-medium text-white hover:bg-blue-700 disabled:opacity-50"
          >
            {busy === 'save' && <Loader2 className="w-4 h-4 animate-spin" />}
            {t('Speichern')}
          </button>
        </div>
      </div>

      <div className="bg-white rounded-lg border border-gray-200 p-6 shadow-sm text-sm text-gray-700 space-y-2">
        <h3 className="text-base font-semibold text-gray-900">{t('Datenschutz')}</h3>
        <p>
          {t('Bei Cloud-Anbietern wird der Text (Diktat oder Transkript) an den gewählten Anbieter gesendet. Audio wird nie gesendet.')}
        </p>
        <p>{t('Mit Ollama oder LM Studio bleibt alles auf Ihrem Computer.')}</p>
      </div>
    </div>
  );
}
