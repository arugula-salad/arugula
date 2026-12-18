// The hooks offer's fact (https://app.arugula.io/issues/iss_fa949b979b607ef8f0414cbe674ab33b):
// Claude Code in a terminal of the shown tab waits for an answer (a
// permission prompt), none of Arugula's hooks has spoken from it
// (`PaneInfo.unhooked`, the daemon's word, which is Claude Code's alone, so
// never Codex), and Claude Code's settings on the owner's machine lack the
// hooks (`hooksSaid`, asked once a page, only while the hint is unseen
// with Tips on: ./index asks only then). Asked as the page's machine comes,
// before any Claude Code: hints aren't asked while someone types, and a
// prompt often comes seconds after the keys that started it, so an answer
// asked for only then would come after a hint whose fact needs none (the
// bell's toast) took the moment. Asked through the client, so a daemon
// reached through control (app.arugula.io, the signed-in desktop app) is
// asked as its own page is (Arugula #2164).
//
// And the restart's (Arugula #2164): the hooks are in now (Turn on, or
// `arugula hooks install` by hand), and a Claude Code that started before
// this page knew so still runs without them: Claude Code reads its hooks
// once, as it starts. Asked again, by the cheap `?part=hooks`, when a
// command that installs them ends in a pane, or the window comes back.

import { paneIds, type Client } from "../client";
import { hooksSaid } from "../ui/agents-setup";
import type { Fact } from "./index";
import { factChanged } from "./facts";

/** What the page knows of the hooks on a client's machine: `on` unknown
 * until the daemon answers; `since`, when this page learned they were in;
 * `asked`, when it last asked. */
interface Known {
  on?: boolean;
  blocked?: boolean;
  since?: number;
  asked: number;
  asking?: boolean;
}

const known = new WeakMap<Client, Known>();

/** Asked again at most this often, as the window comes back. */
const AGAIN_MS = 30_000;

function ask(client: Client, k: Known, again: boolean) {
  k.asking = true;
  k.asked = Date.now();
  void hooksSaid(client, again).then((said) => {
    k.asking = false;
    if (!said) {
      // The daemon didn't say (an older one): as if they were in, as
      // before, and since no time it knows of, so no restart is offered.
      k.on ??= true;
    } else {
      if (said.on && !k.on) k.since = Date.now();
      k.on = said.on;
      k.blocked = said.blocked;
    }
    factChanged();
  });
}

function knownOf(client: Client): Known {
  let k = known.get(client);
  if (!k) {
    k = { asked: 0 };
    known.set(client, k);
    ask(client, k, false);
  }
  return k;
}

/** Turn on worked: in from now. */
export function hooksTurnedOn(client: Client) {
  const k = knownOf(client);
  if (!k.on) k.since = Date.now();
  k.on = true;
  k.blocked = false;
  factChanged();
}

/** Ask again, unless an answer is on its way or came lately. */
function askAgain(client: Client, k: Known) {
  if (!k.asking && Date.now() - k.asked >= AGAIN_MS) ask(client, k, true);
}

/** A command that installs the hooks: `arugula hooks install`, or
 * `arugula setup` (which does it too). */
const INSTALLS = /\barugula\s+(?:--\S+\s+)*(?:hooks\s+install|setup)\b/;

/** The owner's, on a machine of theirs: only they may change its settings. */
const owner = (client: Client) => !!client.state && !client.state.roles;

/** A terminal of the shown tab on the client's own machine, where Claude
 * Code runs without any of its hooks heard. */
function* unhookedClaudes(client: Client) {
  const tab = client.tabView();
  if (!tab) return;
  for (const id of paneIds(tab)) {
    const info = client.info(id);
    if (info?.type === "terminal" && info.unhooked && info.host == null && !client.machine(id)) yield { id, info };
  }
}

export function claudeWaiting(client: Client): Fact | null {
  if (!owner(client)) return null;
  if (knownOf(client).on !== false) return null;
  for (const { id, info } of unhookedClaudes(client)) {
    if (info.attention === "needs_input" && !info.ask) return { pane: id, args: { pane: id } };
  }
  return null;
}

/** Arugula #2399: the offer, once on screen, stays while its pane's Claude
 * Code still runs without the hooks, until it's answered: not only while
 * the prompt waits. The daemon reads a prompt off Claude Code's screen, and
 * a frame drawn in pieces can say it's working a moment, which took the
 * chip away before it could be clicked. */
export function claudeStillUnhooked(client: Client, f: Fact): boolean {
  if (!owner(client) || knownOf(client).on !== false) return false;
  for (const { id } of unhookedClaudes(client)) if (id === f.pane) return true;
  return false;
}

export function claudeBeforeHooks(client: Client): Fact | null {
  if (!owner(client)) return null;
  const k = knownOf(client);
  if (k.on === false) {
    // Put in by hand since: a command that does it ended after the last ask.
    const tab = client.tabView();
    for (const id of tab ? paneIds(tab) : []) {
      const last = client.info(id)?.last;
      if (last?.text && (last.ended_ms ?? 0) > k.asked && INSTALLS.test(last.text)) askAgain(client, k);
    }
    return null;
  }
  if (!k.on || k.blocked || k.since === undefined) return null;
  for (const { id, info } of unhookedClaudes(client)) {
    const started = info.current?.started_ms ?? 0;
    if (started < k.since) return { pane: id, args: { pane: id }, key: `${id}:${started}` };
  }
  return null;
}

/** Back to the window, with the hooks known missing: maybe put in from
 * another terminal meanwhile. */
export function watchHooks(client: Client): () => void {
  const back = () => {
    const k = known.get(client);
    if (document.visibilityState === "visible" && k?.on === false) askAgain(client, k);
  };
  addEventListener("focus", back);
  document.addEventListener("visibilitychange", back);
  return () => {
    removeEventListener("focus", back);
    document.removeEventListener("visibilitychange", back);
  };
}
