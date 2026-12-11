// The fixture page for the hooks offer on a machine reached through
// control (Arugula #2164; hints-hooks-control.spec.ts): the real facts
// (hints/hooks), asked of a stand-in client with `e2e` set, as control's
// page and the signed-in desktop app reach a machine. Its requests are
// what the daemon would answer through the channel, set by the spec
// (`window.__said`); `window.__asked` lists them, and `window.__facts()`
// says what each fact holds now; `window.__last` is the pane's last
// command; `?guest` makes the client a guest's. No daemon or control is involved.

import { claudeBeforeHooks, claudeWaiting, hooksTurnedOn, watchHooks } from "../src/shell/hints/hooks";
import type { Client } from "../src/shell/client";

type W = typeof window & {
  __said: { hooks: boolean };
  __asked: string[];
  __attention: string;
  __started: number;
  __last?: { text: string; ended_ms: number };
  __facts: () => { waiting: unknown; restart: unknown };
  __turnedOn: () => void;
};
const w = window as W;
// `?guest`: someone else's session on the machine (M12's `roles`).
const guest = new URLSearchParams(location.search).has("guest");
w.__said = { hooks: false };
w.__asked = [];
w.__attention = "needs_input";
w.__started = Date.now() - 60_000;

const client = {
  e2e: { daemon: { id: "m_1" } },
  state: { panes: [], ...(guest ? { roles: [[1, "editor"]] } : {}) },
  tabView: () => ({ root: { type: "pane", pane: 3 } }),
  info: (id: number) =>
    id === 3
      ? { id, type: "terminal", unhooked: true, attention: w.__attention, host: null, current: { started_ms: w.__started }, last: w.__last }
      : undefined,
  machine: () => undefined,
  async request(method: string, path: string) {
    w.__asked.push(`${method} ${path}`);
    const claude = { installed: true, tools: true, hooks: w.__said.hooks };
    return { ok: true, status: 200, json: async () => ({ claude }) };
  },
} as unknown as Client;

w.__facts = () => ({ waiting: claudeWaiting(client), restart: claudeBeforeHooks(client) });
w.__turnedOn = () => hooksTurnedOn(client);
watchHooks(client);
document.body.dataset.ready = "1";
