'use client';

import { t } from '@/i18n';
/**
 * Diktino: consent reminder shown before every meeting recording.
 *
 * All recording start paths (home screen, sidebar, tray) call `requestConsent()`
 * and only start when it resolves to `true`.
 */

import { createContext, useCallback, useContext, useRef, useState, ReactNode } from 'react';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Button } from '@/components/ui/button';

export const CONSENT_MESSAGE =
  t("Bitte informieren Sie alle Teilnehmenden, dass die Besprechung aufgezeichnet und transkribiert wird.");

interface RecordingConsentContextType {
  requestConsent: () => Promise<boolean>;
}

const RecordingConsentContext = createContext<RecordingConsentContextType | null>(null);

export function useRecordingConsent(): RecordingConsentContextType {
  const ctx = useContext(RecordingConsentContext);
  if (!ctx) {
    throw new Error('useRecordingConsent must be used within RecordingConsentProvider');
  }
  return ctx;
}

export function RecordingConsentProvider({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const resolverRef = useRef<((value: boolean) => void) | null>(null);

  const settle = useCallback((value: boolean) => {
    const resolve = resolverRef.current;
    resolverRef.current = null;
    setOpen(false);
    resolve?.(value);
  }, []);

  const requestConsent = useCallback(() => {
    // A second request while the dialog is open cancels the first one.
    resolverRef.current?.(false);
    return new Promise<boolean>((resolve) => {
      resolverRef.current = resolve;
      setOpen(true);
    });
  }, []);

  return (
    <RecordingConsentContext.Provider value={{ requestConsent }}>
      {children}
      <Dialog open={open} onOpenChange={(next) => { if (!next) settle(false); }}>
        <DialogContent className="sm:max-w-[480px]">
          <DialogHeader>
            <DialogTitle>{t("Besprechung aufnehmen")}</DialogTitle>
            <DialogDescription className="text-base text-gray-700 pt-2">
              {CONSENT_MESSAGE}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter className="gap-2">
            <Button variant="outline" onClick={() => settle(false)}>
              {t("Abbrechen")}
            </Button>
            <Button className="bg-red-600 hover:bg-red-700 text-white" onClick={() => settle(true)} autoFocus>
              {t("Aufnahme starten")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </RecordingConsentContext.Provider>
  );
}
