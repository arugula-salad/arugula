// Whether the person's own work has run on this load (Arugula #2157): an
// agent's turn in a pane here was working and stopped, its turn done or the
// agent gone. An agent block's turn, or Claude Code's in a terminal this
// page sent an Enter to: a terminal's agent redraws as the page comes (output,
// then quiet), which is no turn of the person's. What
// waits for that: the usage question, the machine's (./machine-telemetry)
// and the account's (trust/overlay), so no launch, first or later, asks
// before the person's own conversation has run. It waits while a hint's
// toast is up too (../hints), so one thing at a time asks.

import type { Client } from "../client";
import type { PaneInfo } from "../../shared/proto";
import { shownHint, subscribeHints } from "../hints";

const agent = (p: PaneInfo) => p.type === "agent" || p.kind === "agent";

let ran = false;
/** Agents' panes seen working, until their turn ends. */
let working = new Set<number>();
let unsubscribe = () => {};
const listeners = new Set<() => void>();

/** Whether the usage question may show now: work has run, and no hint's
 * toast is up. */
export const workRan = () => ran && shownHint()?.hint.place !== "toast";

export function subscribeWork(fn: () => void) {
  listeners.add(fn);
  const off = subscribeHints(fn);
  return () => {
    listeners.delete(fn);
    off();
  };
}

/** Watch the shown machine's panes (each one shown in turn, once ran stays
 * ran). */
export function watchWork(client: Client) {
  unsubscribe();
  working = new Set();
  const check = () => {
    if (ran || !client.state) return;
    const turn = (p: PaneInfo) => agent(p) && p.attention === "working" && (p.type === "agent" || client.typed.has(p.id));
    const now = new Set(client.state.panes.filter(turn).map((p) => p.id));
    const ended = [...working].some((id) => !now.has(id));
    working = now;
    if (!ended) return;
    ran = true;
    listeners.forEach((fn) => fn());
  };
  unsubscribe = client.subscribe(check);
  check();
}
