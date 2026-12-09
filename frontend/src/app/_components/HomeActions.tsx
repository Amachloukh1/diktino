'use client';

import { t } from '@/i18n';
/**
 * Diktino start screen: three large actions.
 *  - Diktieren                  -> /diktat (DictationPanel, system-wide dictation)
 *  - Besprechung aufnehmen      -> existing recording flow (with consent dialog)
 *  - Audiodatei transkribieren  -> existing ImportAudio dialog
 */

import { Mic, Users, FileAudio } from 'lucide-react';
import { useRouter } from 'next/navigation';
import { toast } from 'sonner';
import { useImportDialog } from '@/contexts/ImportDialogContext';

interface HomeActionsProps {
  onStartMeeting: () => Promise<void>;
  disabled?: boolean;
}

interface ActionCardProps {
  title: string;
  description: string;
  icon: React.ReactNode;
  onClick: () => void;
  disabled?: boolean;
  accent: string;
}

function ActionCard({ title, description, icon, onClick, disabled, accent }: ActionCardProps) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className="group flex flex-col items-center text-center gap-4 rounded-2xl border border-gray-200 bg-white p-8 shadow-sm transition-all hover:shadow-md hover:border-gray-300 focus:outline-none focus-visible:ring-2 focus-visible:ring-blue-600 disabled:opacity-50 disabled:cursor-not-allowed min-h-[220px]"
    >
      <span className={`flex h-20 w-20 items-center justify-center rounded-full ${accent}`}>
        {icon}
      </span>
      <span className="text-xl font-semibold text-gray-900">{title}</span>
      <span className="text-sm text-gray-600 leading-relaxed">{description}</span>
    </button>
  );
}

export function HomeActions({ onStartMeeting, disabled }: HomeActionsProps) {
  const router = useRouter();
  const { openImportDialog } = useImportDialog();

  const handleStartMeeting = async () => {
    try {
      await onStartMeeting();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      toast.error(t("Die Aufnahme konnte nicht gestartet werden."), { description: message });
    }
  };

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-5xl mx-auto px-8 py-12">
        <h1 className="text-3xl font-semibold text-gray-900">{t("Was möchten Sie tun?")}</h1>
        <p className="mt-2 text-gray-600">
          {t("Die Spracherkennung läuft direkt auf diesem Gerät.")}
        </p>

        <div className="mt-10 grid grid-cols-1 md:grid-cols-3 gap-6">
          <ActionCard
            title={t("Diktieren")}
            description={t("Text sprechen und direkt als Text erhalten, z. B. für Berichte, Notizen oder E-Mails.")}
            icon={<Mic className="h-10 w-10 text-blue-700" />}
            accent="bg-blue-50"
            onClick={() => router.push('/diktat')}
            disabled={disabled}
          />
          <ActionCard
            title={t("Besprechung aufnehmen")}
            description={t("Eine Besprechung aufnehmen und automatisch mitschreiben lassen.")}
            icon={<Users className="h-10 w-10 text-red-700" />}
            accent="bg-red-50"
            onClick={handleStartMeeting}
            disabled={disabled}
          />
          <ActionCard
            title={t("Audiodatei transkribieren")}
            description={t("Eine vorhandene Aufnahme (z. B. MP3, WAV, M4A) in Text umwandeln.")}
            icon={<FileAudio className="h-10 w-10 text-emerald-700" />}
            accent="bg-emerald-50"
            onClick={() => openImportDialog()}
            disabled={disabled}
          />
        </div>
      </div>
    </div>
  );
}
