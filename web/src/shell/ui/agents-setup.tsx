// Claude Code's hooks are only partly installed (#906: an older install,
// say): said once, as a line under the top bar, once per browser for each
// set of what's missing, with Set it up…, which opens Getting started (Add
// a machine) with Claude Code's one click under it (Lift 7). Only the
// owner's own daemon is asked (`/api/setup?part=agents`), once per page.
// Agent panes' adapters aren't said here: Continue here runs a conversation
// in a terminal, which needs none
// (https://app.arugula.io/issues/iss_fa949b979b607ef8f0414cbe674ab33b), and
// the Start-an-agent dialog says each adapter's state.
//
// And the hooks alone (`turnOnHooks`, `POST /api/setup/hooks`): the hint
// `claude-hooks` (../hints/hooks) on a terminal where Claude Code waits at
// a permission prompt, and `restartClaude` (Arugula #2164) on a terminal
// whose Claude Code started before them (`claude-hooks-restart`). The
// bell's empty drawer offers Getting started's one click (`setUpClaude`).

import { OPS, opPath } from "../ops";
import { useEffect, useState } from "preact/hooks";
import type { Client } from "../client";
import type { PaneId } from "../../shared/proto";
import { openGettingStarted, withCode, type HooksPartial } from "./welcome";

const SAID_KEY = "arugula.agents-nudge";

/** `GET /api/setup?part=agents`. */
interface AgentsSetup {
  claude: {
    installed: boolean;
    tools: boolean;
    /** #505: registered as `illogical` (works until set up again). */ old?: boolean;
    /** Arugula's hooks are in Claude Code's settings (absent: an older daemon). */
    hooks?: boolean;
    /** #395: a policy stops Claude Code running them. */
    hooks_blocked?: string;
    /** #906: only some of them are there. */
    hooks_partial?: HooksPartial;
  };
}

function said(): string[] {
  try {
    return JSON.parse(localStorage.getItem(SAID_KEY) ?? "[]") as string[];
  } catch {
    return [];
  }
}

function remember(keys: string[]) {
  try {
    localStorage.setItem(SAID_KEY, JSON.stringify([...new Set([...said(), ...keys])]));
  } catch {
    // Nothing to remember it in: said again next time.
  }
}

/** #906: hooks only partly installed, said once per browser for each
 * set of what's missing (a release that adds a hook says it again). Not
 * when a policy blocks them: installing the rest wouldn't help. */
function partialKey(s: AgentsSetup | null): string | null {
  const p = s?.claude.hooks_partial;
  if (!p || s?.claude.hooks_blocked) return null;
  return `hooks:${[...p.missing, ...p.outdated].join(",")}${p.rules ? "+rules" : ""}`;
}

export function AgentsNudge({ client }: { client: Client }) {
  const mine = !client.e2e && !client.state?.roles && !navigator.webdriver;
  const [partial, setPartial] = useState<string | null>(null);
  useEffect(() => {
    if (!mine) return;
    void agentsSetup(client).then((s) => {
        const hooks = partialKey(s);
        if (!hooks || said().includes(hooks)) return;
        // Once: shown on this page until acted on, not on the next.
        remember([hooks]);
        setPartial(s?.claude.hooks_partial?.says ?? null);
      });
  }, [mine]);
  if (!partial) return null;
  return (
    <div class="agents-nudge" role="status" data-agents-nudge="hooks">
      <p>
        <span data-agents-nudge-hooks>{withCode(partial)}</span>
      </p>
      <div class="agents-nudge-actions">
        <button
          class="primary"
          data-agents-nudge-setup
          onClick={() => {
            setPartial(null);
            openGettingStarted("agents", client);
          }}
        >
          Set it up…
        </button>
        <button onClick={() => setPartial(null)} data-agents-nudge-hide>
          Not now
        </button>
      </div>
    </div>
  );
}

/** What each client's daemon says of its agents' setup (`/api/setup?part=agents`):
 * asked once per page, by the nudge and the hooks offer alike, through the
 * client, so a daemon reached through control is asked too (Arugula #2164). */
const setupOf = new WeakMap<Client, Promise<AgentsSetup | null>>();

function agentsSetup(client: Client): Promise<AgentsSetup | null> {
  let s = setupOf.get(client);
  if (!s) {
    s = client
      .request("GET", `${opPath("setup.get")}?part=agents`)
      .then((r) => (r.ok ? r.json<AgentsSetup>() : null))
      .catch(() => null);
    setupOf.set(client, s);
  }
  return s;
}

/** Whether Claude Code's settings on the client's machine have Arugula's
 * hooks, and whether something stops Claude Code running them: from
 * Getting started's answer the first time, then from `?part=hooks` (a file
 * read), asked again when the page has reason to think they changed. Null
 * when the daemon didn't say. */
export async function hooksSaid(client: Client, again = false): Promise<{ on: boolean; blocked: boolean } | null> {
  const s = again
    ? await client
        .request("GET", `${opPath("setup.get")}?part=hooks`)
        .then((r) => (r.ok ? r.json<AgentsSetup>() : null))
        .catch(() => null)
    : await agentsSetup(client);
  if (!s?.claude || s.claude.hooks === undefined) return null;
  return { on: s.claude.hooks, blocked: !!s.claude.hooks_blocked };
}

/** Getting started's one click for Claude Code (`POST
 * /api/setup/agents/claude`, which installs the hooks too): whether it
 * worked, and what to say. */
export async function setUpClaude(): Promise<{ ok: boolean; said: string }> {
  const o = await fetch(opPath("setup.agent", { kind: "claude" }), { method: "POST", headers: { "content-type": "application/json" }, body: "{}" })
    .then((r) => r.json() as Promise<{ ok: boolean; error?: string; done?: string[] }>)
    .catch((e: unknown) => ({ ok: false, error: String(e), done: [] }));
  const hooks = o.done?.find((d) => d.includes("hooks")) ?? o.done?.[0];
  return { ok: o.ok, said: o.ok ? (hooks ?? "Set up.") : (o.error ?? "Setting it up didn't work.") };
}

/** The hooks offer's toast once they're in (Arugula #2399): what changed
 * for the person, first. */
export const HOOKS_ON = "Claude Code's prompts now come to cards here and on your phone.";

/** The daemon's lines for what it added and where ("Added Arugula's hooks
 * to ~/.claude/settings.json: …", "Allowed Arugula's read-only commands
 * …"), and its "already". Any other (#395: a policy stops Claude Code
 * running them) is news the person has to act on. */
const ADDED = /^(Added|Allowed) Arugula's |^Claude Code has Arugula's hooks already/;

/** The hooks offer's one click (`POST /api/setup/hooks`: `arugula hooks
 * install`, nothing else), said in a toast. Gone through, it's good news,
 * in the pill's plain tone: what changed for the person, with the file it
 * changed on hover (Arugula #2399). Whether it worked. */
export async function turnOnHooks(client: Client): Promise<boolean> {
  type Said = { ok: boolean; error?: string; fix?: string; done?: string[] };
  const o = await client
    .request(OPS["setup.hooks"].method, opPath("setup.hooks"), {})
    .then((r) => r.json<Said>())
    .catch((e: unknown): Said => ({ ok: false, error: String(e) }));
  if (!o.ok) {
    client.toast(`Couldn't turn them on: ${o.error ?? "it didn't say why"}${o.fix ? `. Run ${o.fix}` : ""}`);
    return false;
  }
  const done = o.done ?? [];
  const news = done.filter((l) => !ADDED.test(l));
  if (news.length) client.toast(news.join(" "), false, done.join("\n"));
  else client.toast(HOOKS_ON, true, done.join("\n") || undefined);
  return true;
}

/** Arugula #2164: the Claude Code in `pane`, started again there on its
 * conversation (`POST /api/panes/N/restart-agent`), so it loads the hooks.
 * Only on a click; a refusal is said in a toast. */
export async function restartClaude(client: Client, pane: PaneId) {
  const r = await client.request(OPS["pane.restart_agent"].method, opPath("pane.restart_agent", { id: pane }), {}).catch(() => null);
  if (r?.ok) return;
  const why = await r?.json<{ error?: string }>().then((v) => v.error).catch(() => undefined);
  client.toast(`Couldn't restart Claude Code: ${why ?? "it didn't say why"}`);
}
