// First run v2's first conversation, and its move (Arugula #2451): with
// #2448's switch on (./first-run.ts), the first chief of staff
// conversation fills the window (app/panel-first-run.tsx), and once it's
// ready it moves into the Overview's panel, for good: the account's pref
// `firstrun.v2.handed` (./seen.ts) keeps that it did.
//
// Ready (agreed with #2452's recipe, recipes/cos-first-run.md): the chief
// of staff's post in its staff room with `post_thread`'s signal
// `first_run_ready`, which control gives the page on the message
// (`ChatMessage.signal`), or the person's own "Open the full app".

import type { ChatMessage } from "./proto";
import { pref, setPref } from "./seen";

/** The account's pref that says the first conversation has moved to the panel. */
export const HANDED = "firstrun.v2.handed";
/** The signal the chief of staff's post carries when the full app is ready. */
export const READY = "first_run_ready";

/** Whether the first conversation has moved to the panel on this account. */
export const handedOver = () => !!pref(HANDED);

/** It has: the full app from now on. */
export const handOver = () => setPref(HANDED, Date.now());

/** Whether a message says the full app is ready: an agent's, with its signal. */
export const saysReady = (m: ChatMessage) => !!m.agent && !m.deleted && m.signal === READY;

/** The view transition's name for the conversation, in the window and then in the panel. */
export const MOVES_AS = "chief-of-staff";

/** The full-window conversation, and the panel it moves into: one element to
 * the eye while the page changes (a view transition, where the webview has
 * one). `change` changes the page; it's done once `landed` finds the panel,
 * which takes the window's name while it moves, or after a second. */
export function moveToPanel(change: () => void, landed: () => HTMLElement | null) {
  const doc = globalThis.document as (Document & { startViewTransition?: (cb: () => Promise<void>) => { finished: Promise<void> } }) | undefined;
  if (!doc?.startViewTransition) return change();
  let panel: HTMLElement | null = null;
  const t = doc.startViewTransition(async () => {
    change();
    for (let i = 0; i < 20 && !(panel = landed()); i++) await new Promise((r) => setTimeout(r, 50));
    panel?.style.setProperty("view-transition-name", MOVES_AS);
  });
  void t.finished.finally(() => panel?.style.removeProperty("view-transition-name"));
}
