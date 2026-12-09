"use client";

import { t } from '@/i18n';
import { Button } from '@/components/ui/button';
import { ButtonGroup } from '@/components/ui/button-group';
import { Copy, Save, Loader2, FileDown } from 'lucide-react';
import { useState } from 'react';
import Analytics from '@/lib/analytics';

interface SummaryUpdaterButtonGroupProps {
  isSaving: boolean;
  isDirty: boolean;
  onSave: () => Promise<void>;
  onCopy: () => Promise<void>;
  /** Diktino: download as Word (.docx). */
  onExportWord?: () => Promise<void>;
}

export function SummaryUpdaterButtonGroup({
  isSaving,
  isDirty,
  onSave,
  onCopy,
  onExportWord,
}: SummaryUpdaterButtonGroupProps) {
  const [exporting, setExporting] = useState(false);
  return (
    <ButtonGroup>
      {/* Save button */}
      <Button
        variant="outline"
        size="sm"
        className={`${isDirty ? 'bg-green-200' : ""}`}
        title={isSaving ? t("Wird gespeichert") : t("Änderungen speichern")}
        onClick={() => {
          Analytics.trackButtonClick('save_changes', 'meeting_details');
          onSave();
        }}
        disabled={isSaving}
      >
        {isSaving ? (
          <>
            <Loader2 className="animate-spin" />
            <span className="hidden @[40rem]:inline">{t("Wird gespeichert …")}</span>
          </>
        ) : (
          <>
            <Save />
            <span className="hidden @[40rem]:inline">{t("Speichern")}</span>
          </>
        )}
      </Button>

      {/* Copy button */}
      <Button
        variant="outline"
        size="sm"
        title={t("Zusammenfassung kopieren")}
        onClick={() => {
          Analytics.trackButtonClick('copy_summary', 'meeting_details');
          onCopy();
        }}
        className="cursor-pointer"
      >
        <Copy />
        <span className="hidden @[40rem]:inline">{t("Kopieren")}</span>
      </Button>

      {onExportWord && (
        <Button
          variant="outline"
          size="sm"
          title={t("Zusammenfassung als Word-Datei (.docx) speichern")}
          disabled={exporting}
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
          <span className="hidden @[40rem]:inline">Word</span>
        </Button>
      )}

    </ButtonGroup>
  );
}
