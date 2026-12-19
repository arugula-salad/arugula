// The phone offer's fact (Arugula issue iss_a2ad28a0f67e61e8fe081d8121e37c3e,
// the onboarding prototype's tab 4b): a pane sat at a prompt, or with its
// turn finished, for 5 minutes or more while the person was away (the
// window hidden or not focused, or no key, click or scroll for 5 minutes),
// on a machine with no account. It's said when they come back, once a day
// at most (its key is the day), and never on a joined machine: there, the
// phone has it already.
//
// Arugula #2403: a pointer only passing over isn't someone back, since a
// window that keeps its focus while they're elsewhere (an app in a VM, a
// second screen) sees it whenever the mouse crosses it. And a finished turn
// waited for them as much as a prompt: with Claude Code's hooks on, its
// turn ends done, and stays so in a window that kept its focus until
// someone looks again.
//
// And (#2403's option A) the first wait while they're at the app says the
// phone at once (`firstWaitHere`, "Answer these from your phone"), rather
// than only once they've been away 5 minutes: one that began while they
// were away is said as how long it waited, in its place.

import type { Client } from "../client";
import type { PaneId, PaneInfo } from "../../shared/proto";
import type { Fact } from "./index";
import { factChanged } from "./facts";
import { controlState, subscribeControlState } from "../ui/control-state";
import { PHONE } from "../../shared/ui/phone";

export const AWAY_MS = 5 * 60 * 1000;

/** When they stepped away (hidden, blurred), null while they're here. */
let leftAt: number | null = null;
let lastInput = Date.now();
/** Waiting on them: it asks, or its turn (or command) finished. */
const waitsOnThem = (p: PaneInfo) => p.attention === "needs_input" || p.attention === "done";

/** When this page first saw each pane waiting, for one with no reason. */
const waitingSince = new Map<PaneId, number>();
/** What they came back to: the pane that waited longest while they were
 * away, how long it had waited, and the day, the fact's key: said once a
 * day, and kept on screen once said, though the prompt is answered. */
let cameBack: { pane: PaneId; minutes: number; day: string } | null = null;
/** Something waited on them while they were at the app: held for the
 * page once true, so it stays on screen when the prompt's answered first. */
let waitedHere = false;
let client: Client | null = null;
let watching = false;

/** Today, as the fact's key (2026-11-23). */
const today = () => new Date().toLocaleDateString("en-CA");

const here = () => document.visibilityState === "visible" && document.hasFocus();
/** At the app: the window's theirs, and they've touched it lately. */
const present = () => here() && Date.now() - lastInput < AWAY_MS;

function waiting(c: Client): { pane: PaneId; since: number }[] {
  const now = Date.now();
  const panes = (c.state?.panes ?? []).filter(waitsOnThem);
  for (const id of waitingSince.keys()) if (!panes.some((p) => p.id === id)) waitingSince.delete(id);
  return panes.map((p) => {
    if (!waitingSince.has(p.id)) waitingSince.set(p.id, now);
    return { pane: p.id, since: p.reason?.since_ms ?? waitingSince.get(p.id)! };
  });
}

/** Input, or the window back: if they were away, what waited for them. */
function back() {
  const now = Date.now();
  const from = leftAt ?? (now - lastInput >= AWAY_MS ? lastInput : null);
  lastInput = now;
  if (!here()) {
    leftAt ??= now;
    return;
  }
  leftAt = null;
  if (from === null || !client) return;
  let best: { pane: PaneId; since: number } | null = null;
  for (const w of waiting(client)) if (now - Math.max(w.since, from) >= AWAY_MS && (!best || w.since < best.since)) best = w;
  if (best) cameBack = { pane: best.pane, minutes: Math.floor((now - best.since) / 60_000), day: today() };
  // Back: what began waiting while they were away is said now, as how long
  // it waited or as the first wait.
  factChanged();
}

/** Hidden, or blurred: once focus settles, since a frame in a pane (a
 * block's site) takes it with a blur too. */
function away() {
  const at = Date.now();
  setTimeout(() => {
    if (!here()) leftAt ??= at;
  });
}

function watch() {
  watching = true;
  for (const e of ["keydown", "pointerdown", "wheel"]) addEventListener(e, back, { capture: true, passive: true });
  addEventListener("focus", back);
  addEventListener("blur", away);
  document.addEventListener("visibilitychange", () => (document.visibilityState === "visible" ? back() : away()));
  subscribeControlState(factChanged);
}

export function waitedWhileAway(c: Client): Fact | null {
  client = c;
  if (!watching) watch();
  // Only the owner's own page knows (control-state), and only says
  // not_joined with no account.
  if (controlState()?.state !== "not_joined") return null;
  waiting(c);
  return cameBack && { key: cameBack.day, args: { pane: cameBack.pane, minutes: cameBack.minutes } };
}

/** The first wait while they're at the app, with no account here: said at
 * once (Arugula #2403). Not on a phone's own page, which is the phone; and
 * not once they came back to something that waited 5 minutes, which
 * `waitedWhileAway` says instead. */
export function firstWaitHere(c: Client): Fact | null {
  client = c;
  if (!watching) watch();
  if (controlState()?.state !== "not_joined" || matchMedia(PHONE).matches || cameBack) return null;
  waitedHere ||= present() && waiting(c).length > 0;
  return waitedHere ? { args: {} } : null;
}
