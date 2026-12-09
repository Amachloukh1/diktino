// Texts sent to the AI provider for Zusammenfassung/Protokoll notes and changes.

import { needsChunking } from './chunking';

/** Put the user's notes in front of the transcript (see server prompts). */
export function withHints(transcript: string, hints: string): string {
  const h = hints.trim();
  return h ? `Hinweise der Nutzerin oder des Nutzers: ${h}\n\n${transcript}` : transcript;
}

/** Input of the server task "ueberarbeiten". The transcript is left out when it is very long. */
export function buildRevisionText(document: string, wish: string, transcript: string): string {
  const parts = [`## Bisheriger Text\n\n${document.trim()}`, `## Wunsch\n\n${wish.trim()}`];
  if (transcript.trim() && !needsChunking(transcript)) parts.push(`## Transkript\n\n${transcript.trim()}`);
  return parts.join('\n\n');
}
