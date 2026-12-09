import { useEffect, useState } from 'react';

/**
 * Light / dark appearance. "system" follows the operating system.
 * The choice is kept in localStorage and applied as the `dark` class on <html>.
 */
export type ThemeChoice = 'light' | 'dark' | 'system';

const STORAGE_KEY = 'ui-theme';
const listeners = new Set<(dark: boolean) => void>();
let mediaListenerInstalled = false;

export function getThemeChoice(): ThemeChoice {
  if (typeof window === 'undefined') return 'system';
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (saved === 'light' || saved === 'dark' || saved === 'system') return saved;
  } catch {
    /* storage unavailable */
  }
  return 'system';
}

function systemPrefersDark(): boolean {
  return typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-color-scheme: dark)').matches;
}

export function isDark(choice: ThemeChoice = getThemeChoice()): boolean {
  return choice === 'dark' || (choice === 'system' && systemPrefersDark());
}

export function applyTheme(choice: ThemeChoice = getThemeChoice()): void {
  if (typeof document === 'undefined') return;
  const dark = isDark(choice);
  document.documentElement.classList.toggle('dark', dark);
  listeners.forEach((l) => l(dark));
  if (!mediaListenerInstalled && window.matchMedia) {
    mediaListenerInstalled = true;
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
      if (getThemeChoice() === 'system') applyTheme('system');
    });
  }
}

export function setThemeChoice(choice: ThemeChoice): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, choice);
  } catch {
    /* storage unavailable */
  }
  applyTheme(choice);
}

/** Subscribe to dark/light changes (returns the unsubscribe function). */
export function onThemeChange(listener: (dark: boolean) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}


/** React hook: true while the dark appearance is active. */
export function useIsDark(): boolean {
  const [dark, setDark] = useState(() => isDark());
  useEffect(() => {
    setDark(isDark());
    const off = onThemeChange(setDark);
    return () => {
      off();
    };
  }, []);
  return dark;
}
