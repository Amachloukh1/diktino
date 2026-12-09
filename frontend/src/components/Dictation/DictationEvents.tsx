'use client';

import { t } from '@/i18n';
/**
 * App-wide listener for dictation notices. Mounted once in the root layout so
 * German toasts appear on every page (the hotkey works from any page and
 * while the window is in the tray; the overlay pill covers the hidden case).
 */

import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import { DICTATION_EVENTS, DictationHistoryEntry, DictationNotice } from './types';

export function DictationEvents() {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];

    (async () => {
      try {
        const offNotice = await listen<DictationNotice>(DICTATION_EVENTS.notice, ({ payload }) => {
          if (payload.kind === 'offline') {
            toast.warning(payload.message, {
              description: t("Der Text wurde ohne KI-Verbesserung übernommen."),
            });
          } else if (payload.kind === 'error') {
            toast.error(payload.message);
          } else {
            toast(payload.message);
          }
        });
        const offResult = await listen<DictationHistoryEntry>(DICTATION_EVENTS.result, ({ payload }) => {
          if (payload.delivery === 'clipboard') {
            toast.success(t("Diktat in die Zwischenablage kopiert."));
          }
        });
        if (cancelled) {
          offNotice();
          offResult();
        } else {
          unlisteners.push(offNotice, offResult);
        }
      } catch (e) {
        console.warn('[Diktat] Ereignisse nicht verfügbar', e);
      }
    })();

    return () => {
      cancelled = true;
      unlisteners.forEach((u) => u());
    };
  }, []);

  return null;
}

export default DictationEvents;
