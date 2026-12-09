import React from 'react';
import { Lock, Sparkles, Cpu } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { OnboardingContainer } from '../OnboardingContainer';
import { useOnboarding } from '@/contexts/OnboardingContext';
import { LANGUAGES as UI_LANGUAGES, getLang, setLang, type Lang, t } from '@/i18n';

export function WelcomeStep() {
  const { goNext } = useOnboarding();

  const features = [
    {
      icon: Lock,
      title: t("Die Spracherkennung läuft direkt auf diesem Gerät"),
    },
    {
      icon: Sparkles,
      title: t("Zusammenfassungen und Protokolle mit Ihrer eigenen KI"),
    },
    {
      icon: Cpu,
      title: t("Diktat und Transkription funktionieren auch ohne Internet"),
    },
  ];

  return (
    <OnboardingContainer
      title={t("Willkommen bei Diktino")}
      description={t("Diktieren, Besprechungen aufnehmen und Audiodateien in Text umwandeln.")}
      step={1}
      hideProgress={true}
    >
      <div className="flex flex-col items-center space-y-10">
        {/* Interface language */}
        <div className="flex gap-2" role="radiogroup" aria-label="Language">
          {UI_LANGUAGES.map((l) => (
            <button
              key={l.code}
              type="button"
              role="radio"
              aria-checked={getLang() === l.code}
              onClick={() => setLang(l.code as Lang)}
              className={`rounded-full border px-3 py-1 text-sm ${
                getLang() === l.code ? 'border-gray-900 bg-gray-900 text-white' : 'border-gray-300 text-gray-700 hover:bg-gray-50'
              }`}
            >
              {l.label}
            </button>
          ))}
        </div>

        {/* Divider */}
        <div className="w-16 h-px bg-gray-300" />

        {/* Features Card */}
        <div className="w-full max-w-md bg-white rounded-lg border border-gray-200 shadow-sm p-6 space-y-4">
          {features.map((feature, index) => {
            const Icon = feature.icon;
            return (
              <div key={index} className="flex items-start gap-3">
                <div className="flex-shrink-0 mt-0.5">
                  <div className="w-5 h-5 rounded-full bg-gray-100 flex items-center justify-center">
                    <Icon className="w-3 h-3 text-gray-700" />
                  </div>
                </div>
                <p className="text-sm text-gray-700 leading-relaxed">{feature.title}</p>
              </div>
            );
          })}
        </div>

        {/* CTA Section */}
        <div className="w-full max-w-xs space-y-3">
          <Button
            onClick={goNext}
            className="w-full h-11 bg-gray-900 hover:bg-gray-800 text-white"
          >
            {t("Einrichtung starten")}
          </Button>
          <p className="text-xs text-center text-gray-500">{t("Dauert nur wenige Minuten")}</p>
        </div>
      </div>
    </OnboardingContainer>
  );
}
