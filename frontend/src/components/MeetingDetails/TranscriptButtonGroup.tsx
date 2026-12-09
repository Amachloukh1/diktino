"use client";

import { t } from '@/i18n';
import { useState, useCallback, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Button } from '@/components/ui/button';
import { ButtonGroup } from '@/components/ui/button-group';
import { Copy, FileDown, FolderOpen, Loader2, RefreshCw } from 'lucide-react';
import { RetranscribeDialog } from './RetranscribeDialog';
import { useConfig } from '@/contexts/ConfigContext';


interface TranscriptButtonGroupProps {
  transcriptCount: number;
  onCopyTranscript: () => void;
  /** Diktino: download as Word (.docx). */
  onExportWord?: () => Promise<void>;
  onOpenMeetingFolder: () => Promise<void>;
  meetingId?: string;
  meetingFolderPath?: string | null;
  onRefetchTranscripts?: () => Promise<void>;
}


export function TranscriptButtonGroup({
  transcriptCount,
  onCopyTranscript,
  onExportWord,
  onOpenMeetingFolder,
  meetingId,
  meetingFolderPath,
  onRefetchTranscripts,
}: TranscriptButtonGroupProps) {
  const { betaFeatures } = useConfig();
  const [showRetranscribeDialog, setShowRetranscribeDialog] = useState(false);
  const [exporting, setExporting] = useState(false);
  // Diktino: when audio is deleted after transcription there is nothing
  // to re-transcribe, so the button is hidden.
  const [audioIsKept, setAudioIsKept] = useState(false);

  useEffect(() => {
    invoke<{ deleteAudioAfterTranscription: boolean }>('diktat_get_config')
      .then((cfg) => setAudioIsKept(!cfg.deleteAudioAfterTranscription))
      .catch(() => setAudioIsKept(false));
  }, []);

  const handleRetranscribeComplete = useCallback(async () => {
    if (onRefetchTranscripts) {
      await onRefetchTranscripts();
    }
  }, [onRefetchTranscripts]);

  const canRetranscribe = betaFeatures.importAndRetranscribe && audioIsKept && !!meetingId && !!meetingFolderPath;

  return (
    <div className="flex flex-wrap items-center justify-center w-full gap-2">
      <ButtonGroup>
        <Button
          variant="outline"
          size="sm"
          className="px-2 @[22rem]:px-3"
          onClick={onCopyTranscript}
          disabled={transcriptCount === 0}
          title={transcriptCount === 0 ? t("Kein Transkript vorhanden") : t("Transkript kopieren")}
        >
          <Copy />
          <span className="hidden @[22rem]:inline">{t("Kopieren")}</span>
        </Button>

        {onExportWord && (
          <Button
            variant="outline"
            size="sm"
            className="px-2 @[22rem]:px-3"
            disabled={transcriptCount === 0 || exporting}
            title={transcriptCount === 0 ? t("Kein Transkript vorhanden") : t("Transkript als Word-Datei (.docx) speichern")}
            onClick={async () => {
              setExporting(true);
              try {
                await onExportWord();
              } finally {
                setExporting(false);
              }
            }}
          >
            {exporting ? <Loader2 className="animate-spin" /> : <FileDown />}
            <span className="hidden @[22rem]:inline">Word</span>
          </Button>
        )}

        <Button
          size="sm"
          variant="outline"
          className="px-2 @[22rem]:px-4"
          onClick={() => onOpenMeetingFolder()}
          title={t("Ordner der Besprechung öffnen")}
        >
          <FolderOpen className="@[22rem]:mr-2" size={18} />
          <span className="hidden @[22rem]:inline">{t("Ordner")}</span>
        </Button>

        {canRetranscribe && (
          <Button
            size="sm"
            variant="outline"
            className="px-2 @[22rem]:px-4"
            onClick={() => setShowRetranscribeDialog(true)}
            title={t("Aufnahme erneut transkribieren")}
          >
            <RefreshCw className="@[22rem]:mr-2" size={18} />
            <span className="hidden @[22rem]:inline">{t("Neu transkribieren")}</span>
          </Button>
        )}
      </ButtonGroup>

      {canRetranscribe && meetingId && meetingFolderPath && (
        <RetranscribeDialog
          open={showRetranscribeDialog}
          onOpenChange={setShowRetranscribeDialog}
          meetingId={meetingId}
          meetingFolderPath={meetingFolderPath}
          onComplete={handleRetranscribeComplete}
        />
      )}
    </div>
  );
}
