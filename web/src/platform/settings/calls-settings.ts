// An owner's voice call settings (Arugula #1924, aru-146), as the server's
// settings registry keeps them: their keys, what they hold, and how the
// Calls section (./calls.tsx) says them. No project layer: they are the
// owner's alone. Run with `node --experimental-strip-types` in its test.

import type { EffectiveSetting } from "./overrides";
import { joined } from "./summary.ts";

/** Whether the owner's rooms have calls: unless it's false. */
export const CALLS = "calls";
/** Whether its calls are transcribed: unless it's false. */
export const TRANSCRIPTION = "call_transcription";
/** Where a call's speech is turned into text: `local`, or `cloud` once there is one. */
export const STT = "call_stt";
/** How many days what's said on calls is kept: transcripts, summaries and
 * guided sessions' logs (Arugula #2344). The server's default unless the
 * owners change it; none from an older server: as long as their thread. */
export const TRANSCRIPT_DAYS = "call_transcript_days";

/** The days Keep offers. An older server's none shows as it's set. */
export const KEEP_DAYS: readonly (number | null)[] = [7, 30, 90, 365];

export interface Calls {
  calls: boolean;
  transcription: boolean;
  stt: string;
  days: number | null;
  /** Whether the owners set the days, not the server's default. */
  daysSet: boolean;
}

/** A number of days to keep transcripts, in words. */
export function keepWords(days: number | null): string {
  if (days === null) return "As long as the thread";
  if (days === 1) return "1 day";
  if (days === 365) return "A year";
  return `${days} days`;
}

/** The days to offer: [`KEEP_DAYS`], and what's set when it's another. */
export function keepChoices(days: number | null): (number | null)[] {
  return KEEP_DAYS.includes(days) ? [...KEEP_DAYS] : [...KEEP_DAYS, days].sort((a, b) => (a ?? 0) - (b ?? 0));
}

/** The four, from an owner's settings: null where the server has none of
 * them yet, so a page ahead of its server shows nothing. */
export function callsOf(all: readonly EffectiveSetting[]): Calls | null {
  const of = (k: string) => all.find((s) => s.key === k);
  const [c, t, s, d] = [of(CALLS), of(TRANSCRIPTION), of(STT), of(TRANSCRIPT_DAYS)];
  if (!c || !t || !s || !d) return null;
  return {
    calls: c.value !== false,
    transcription: t.value !== false,
    stt: typeof s.value === "string" ? s.value : "local",
    days: typeof d.value === "number" ? d.value : null,
    daysSet: d.source !== "default",
  };
}

/** Beside Keep: the default, said as one, until the owners change it. */
export function keepNote(c: Calls): string {
  return c.daysSet || c.days === null ? "" : `${keepWords(c.days)} unless you change it.`;
}

/** What's set, in a few words, for Settings' list. */
export function callsSummary(c: Calls): string {
  if (!c.calls) return "Off";
  if (!c.transcription) return joined("On", "Not transcribed");
  return joined("On", "Transcribed", c.days !== null && `Kept ${keepWords(c.days).toLowerCase()}`);
}
