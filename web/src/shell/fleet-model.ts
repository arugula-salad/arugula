// The swarm's model (M26): what group each pane is in, what colour its kind
// is, how busy it is, and which card on the "needs you" rail its reason
// lands on. Pure functions over the fleet's merged panes (M25), so the field
// and the rail agree and the tests can check them directly.

import { cleanTitle } from "../shared/titles";
import type { Fleet, FleetPane } from "./fleet";
import { gateKey, type Action, type ActRequest, type ActResponse, type Reason, type WorkKind } from "../shared/proto";
import { agentRunning, NEEDS_YOU } from "../shared/needs-you";
import { boardGroup } from "../shared/boards/text";
import type { FlagName } from "./client";

// "owner", not "person": it groups by whose a pane is, and a team owns
// some (UI audit #172).
export type GroupBy = "project" | "machine" | "kind" | "session" | "owner" | "board";
export const GROUPINGS: GroupBy[] = ["project", "machine", "kind", "session", "owner", "board"];

/** Each grouping's button, in sentence case. */
export const GROUPING_LABEL: Record<GroupBy, string> = {
  // A git repository, not a project on the platform page (Arugula #639); the
  // key stays, so a saved choice still works.
  project: "Repo",
  machine: "Machine",
  kind: "Kind",
  session: "Session",
  owner: "Owner",
  board: "Board",
};

/** The prototype's palette, one colour per kind. */
export const KINDS: Record<WorkKind, [number, number, number]> = {
  shell: [138, 160, 190],
  build: [242, 176, 70],
  test: [110, 210, 140],
  agent: [185, 140, 255],
  server: [80, 205, 200],
  logs: [100, 125, 165],
  editor: [240, 130, 165],
  // M35: a studio box.
  app: [130, 200, 90],
  // M36: a pull request.
  pr: [235, 150, 110],
  // M37: an issue.
  issue: [215, 190, 95],
  // M43: the Managoat account view (removed; an older daemon may still say it).
  managoat: [120, 170, 250],
};

/** Each kind in words, for the legend (UI audit #172). */
export const KIND_LABEL: Record<WorkKind, string> = {
  shell: "Shell",
  build: "Build",
  test: "Test",
  agent: "Agent",
  server: "Server",
  logs: "Logs",
  editor: "Editor",
  app: "Studio app",
  pr: "Pull request",
  issue: "Issue",
  managoat: "Managoat",
};

/** The kinds only a Labs flag brings, by that flag: a studio app comes with
 * `studio`, as its block does (../blocks/lazy.ts). Managoat's is retired:
 * no one turns it on (an older daemon may still say it). */
const LABS_KINDS: Partial<Record<WorkKind, FlagName | null>> = { app: "studio", managoat: null };

/** The kinds the legend lists: every kind, but a Labs one only where `on`
 * says its flag is (https://app.arugula.io/issues/iss_78ce975b330e471f9827d13cb22024bb). */
export function legendKinds(on: (flag: FlagName) => boolean): WorkKind[] {
  return (Object.keys(KINDS) as WorkKind[]).filter((k) => {
    const flag = LABS_KINDS[k];
    return flag === undefined || (flag !== null && on(flag));
  });
}

/** Agents as people name them, by the ids panes and asks carry
 * (`claude-code`, `claude`): "Claude Code" (UI audit #172). */
const AGENTS: Record<string, string> = {
  claude: "Claude Code",
  "claude-code": "Claude Code",
  codex: "Codex",
  gemini: "Gemini",
  aider: "Aider",
  opencode: "OpenCode",
  "cursor-agent": "Cursor Agent",
  // hud writes its own name in lower case.
  hud: "hud",
};

/** An agent's name in words: a known id's, else its first letter up (and
 * an id's dashes as spaces). */
export function agentDisplay(id: string): string {
  const known = AGENTS[id.toLowerCase()];
  if (known) return known;
  const up = id.charAt(0).toUpperCase() + id.slice(1);
  return /^[\w.-]+$/.test(id) ? up.replace(/[-_]/g, " ") : up;
}

/** A reason's line with an agent's id at its start in words ("claude-code
 * is done" reads "Claude Code is done"). */
export function headlineOf(r: Reason): string {
  return r.headline.replace(/^[\w-]+(?=\s)/, (id) => AGENTS[id.toLowerCase()] ?? id);
}

/** A command as words when it's an agent's: `claude.exe --resume <uuid>`
 * (or `/usr/bin/claude …`) says "Claude Code"; anything else is itself. */
export function readableCommand(cmd: string): string {
  const program = cmd.trim().split(/\s+/)[0]?.replace(/^"|"$/g, "") ?? "";
  const name = program.split(/[\\/]/).pop()!.replace(/\.exe$/i, "").toLowerCase();
  return AGENTS[name] ?? cmd;
}

/** What a reason looks like on the rail. */
export const REASON_COL: Record<Reason["kind"], [number, number, number]> = {
  ask: [185, 140, 255],
  failed: [255, 84, 104],
  exited: [255, 84, 104],
  done: [99, 224, 160],
  input: [255, 192, 77],
  paused: [110, 170, 255],
  errors: [255, 84, 104],
  conflict: [255, 140, 60],
  diff: [185, 140, 255],
  gate: [255, 192, 77],
};

/** An editor that joined the swarm (M28): no tab, no PTY. Following it
 * opens a view of its cursor instead of a tab. */
export function isPresence(p: FleetPane): boolean {
  return p.info.type === "editor" && !!p.info.editor && p.session === null;
}

/** An editor whose cursor can be followed: one that joined, an editor
 * block whose window is connected, or nvim in a pane with arugula.nvim
 * (without it, the daemon reads nvim's file and cursor but has no follow
 * stream: `no_follow`, #1730). */
export function followable(p: FleetPane): boolean {
  return !!p.info.editor && !p.info.editor.no_follow && !p.stale;
}

/** Where an editor's cursor is, for a card or a preview: `src/a.rs:12`. */
export function editorAt(p: FleetPane): string | null {
  if (!p.info.editor || !p.info.file) return null;
  return p.info.editor.line ? `${p.info.file}:${p.info.editor.line}` : p.info.file;
}

export function kindOf(p: FleetPane): WorkKind {
  if (p.info.kind) return p.info.kind;
  if (p.info.type === "agent") return "agent";
  if (p.info.type === "app") return "app";
  if (p.info.type === "forge") return "pr";
  if (p.info.type === "browser") return "server";
  return "shell";
}

/** Live: an agent that runs, or any other pane its machine still has. The
 * top bar's "N running" and the Overview's Running line count these (Arugula #1735). */
export const live = (p: FleetPane) => !p.stale && p.info.reason?.kind !== "exited" && (kindOf(p) !== "agent" || agentRunning(p.info));

/** Where a pane with no git project groups by project: its working
 * directory's top directory under a home directory (`~/dev/x` is "dev"),
 * else its first path component ("/tmp"). S16 found most panes are outside
 * any repository, so this is most of the field, never one "none" pile. */
export function dirGroup(cwd: string | null | undefined, host: string): string {
  if (!cwd) return `~ on ${host}`;
  const home = /\/(?:home|Users)\/[^/]+(?:\/([^/]+))?/.exec(cwd) ?? (/^\/root(?:\/([^/]+))?/.exec(cwd) as RegExpExecArray | null);
  if (home) return home[1] ? `~/${home[1]}` : "~";
  const top = cwd.split("/").filter(Boolean)[0];
  return top ? `/${top}` : "/";
}

/** Whose a pane is, for clustering by owner (M30): you, a teammate, or a
 * team. */
export function ownerOf(p: FleetPane): string {
  if (!p.person || p.person.kind === "me") return "you";
  return p.person.kind === "team" ? `team ${p.person.name}` : p.person.name;
}

export function groupOf(p: FleetPane, by: GroupBy): string {
  switch (by) {
    case "project":
      return p.info.project?.name ?? dirGroup(p.info.cwd, p.host);
    case "machine":
      return p.info.host != null ? `${p.host} vm${p.info.host}` : p.host;
    case "kind":
      return kindOf(p);
    case "session":
      return p.session ? `${p.session.name} · ${p.host}` : p.host;
    case "owner":
      return ownerOf(p);
    case "board":
      return boardGroup(p.info.on_issue);
  }
}

/** How busy a pane looks, 0..1: brightness, and how hard it's pulled to the
 * middle of its cluster. */
export function activityOf(p: FleetPane): number {
  // A machine that isn't reachable: what it last said isn't busy now.
  if (p.stale) return 0.04;
  const bps = p.info.activity?.bps ?? 0;
  if (bps > 0) return Math.min(1, 0.4 + Math.log10(bps + 1) / 5);
  if (p.info.attention === "working" || p.info.current) return 0.35;
  return 0.04;
}

/** A pane's reason, while it still wants someone. */
export function reasonOf(p: FleetPane): Reason | null {
  const r = p.info.reason;
  if (!r || (p.info.attention !== "needs_input" && p.info.attention !== "done")) return null;
  return r;
}

/** The rail card a reason lands on: its bundle key, with "here" (the daemon
 * the pane is on) named, so failures bundle by machine across the fleet;
 * asks bundle by project and agent across machines; the rest one each. */
export function bundleOf(p: FleetPane, r: Reason): string {
  if (!r.bundle) return `one:${p.key}`;
  if (r.kind === "failed" || r.kind === "exited") {
    const [kind, ...rest] = r.bundle.split(":");
    const machine = rest.join(":");
    return `${kind}:${machine === "here" ? p.host : `${p.host}/${machine}`}`;
  }
  return r.bundle;
}

/** What a card is called, for one pane or a bundle of `n`. */
export function cardTitle(r: Reason, n: number, machines: string[], agent?: string): string {
  const where = machines.length > 1 ? "several machines" : machines[0];
  switch (r.kind) {
    case "ask":
      if (n > 1) return `${n} agents ask`;
      return `${agentDisplay(agent ?? r.ask?.agent ?? "An agent")} asks`;
    case "failed":
      return n > 1 ? `${n} failed on ${where}` : "Failed";
    case "exited":
      return n > 1 ? `${n} exited on ${where}` : "Exited";
    case "done":
      return n > 1 ? `${n} finished` : "Finished";
    case "input":
      // One label for it everywhere (UI audit #154).
      return NEEDS_YOU;
    case "paused":
      return n > 1 ? `${n} debuggers paused` : "Debugger paused";
    case "errors":
      return n > 1 ? `${n} editors have errors` : "Errors after a save";
    case "conflict":
      return n > 1 ? `${n} merge conflicts` : "Merge conflict";
    case "diff":
      return n > 1 ? `${n} edits wait` : "Claude Code wants to edit";
    case "gate":
      // M36: a review asked of you is a gate too.
      if (r.gate?.source.kind === "forge") return n > 1 ? `${n} reviews asked of you` : "Review requested";
      // #621: a workspace decision point's question.
      if (r.gate?.source.kind === "point") return n > 1 ? `${n} decisions wait on you` : "A decision waits on you";
      return n > 1 ? `${n} workspaces wait at gates` : "Waits at a gate";
  }
}

/** A card's text with long paths cut to their last part (a scratchpad
 * path is most of a command otherwise); the card's tooltip has it all. */
export function shortPaths(t: string): string {
  return t.replace(/(?:\/[^\s/]+){3,}\/([^\s/]+)/g, "…/$1");
}

/** How long a finished pane still wants you once it's been shown. */
export const DONE_MS = 15_000;

/** When each finished pane was first shown, on any view (the swarm's rail
 * or Chat's Activity), by `pane@since`: for this page's life. */
const doneShown = new Map<string, number>();

/** Whether a pane wants you: it has a reason, and if that's only that it
 * finished, it hasn't been on show for 15 s yet. The swarm's rail and
 * Activity both read this, so they list the same. */
export function wantsYou(p: FleetPane, now = Date.now()): boolean {
  const r = reasonOf(p);
  if (!r) return false;
  if (r.kind !== "done") return true;
  const at = doneShown.get(`${p.key}@${r.since_ms}`);
  return at === undefined || now - at < DONE_MS;
}

/** These panes are on show now: a finished one's 15 s start. */
export function shownNow(panes: FleetPane[], now = Date.now()) {
  for (const p of panes) {
    const r = reasonOf(p);
    if (r?.kind === "done" && !doneShown.has(`${p.key}@${r.since_ms}`)) doneShown.set(`${p.key}@${r.since_ms}`, now);
  }
}

/** While `held` (the pointer is over the list), the items as they were:
 * cleared ones kept in place (`gone`), new ones after them, so nothing
 * slides under a click. Else just `now`. */
export function holdStill<T extends { key: string }>(held: boolean, kept: T[], now: T[], gone: (t: T) => T, done: Set<string> = new Set()): T[] {
  if (!held) return now;
  const byKey = new Map(now.map((t) => [t.key, t]));
  // One you acted on here goes at once: holding still is for those that
  // clear elsewhere, under your pointer.
  const still = kept.filter((k) => byKey.has(k.key) || !done.has(k.key));
  return [...still.map((k) => byKey.get(k.key) ?? gone(k)), ...now.filter((t) => !still.some((k) => k.key === t.key))];
}

/** What a pane is doing, in a word or a line: the title its program set
 * (Claude Code's is the task, so eight `claude --resume` panes read
 * apart), unless that's a shell's own "user@host: dir"; else its command. */
export function whatItDoes(p: FleetPane): string {
  const title = cleanTitle(p.info.title ?? "");
  const shells = /^[^\s@]+@[^\s:]+:/.test(title);
  const cmd = p.info.current?.text || p.info.command;
  return (!shells && title) || (cmd && readableCommand(cmd)) || KIND_LABEL[kindOf(p)] || kindOf(p);
}

/** A machine's name as a card shows it: a Mac's `.local` (or a LAN's
 * `.lan`, `.home`) adds nothing and pushes the rest off the card. */
export function shortHost(name: string): string {
  return name.replace(/\.(local|lan|home)$/i, "");
}

/** Answer what `panes` ask, through each one's machine (`/api/attention/act`):
 * one pane by its question's id or its gate's key, several at once. The
 * first refusal's words, or null. */
export async function act(fleet: Fleet, panes: FleetPane[], action: Action, extra: Partial<ActRequest> = {}): Promise<string | null> {
  const hosts = new Map<string, FleetPane[]>();
  for (const p of panes) hosts.set(p.host, [...(hosts.get(p.host) ?? []), p]);
  let err: string | null = null;
  await Promise.all(
    [...hosts].map(async ([host, ps]) => {
      const r = ps[0].info.reason;
      // What it answers: a question or approval's id, or a gate's key (M34).
      const id = r?.ask?.id ?? (r?.gate ? gateKey(r.gate) : undefined);
      const body: ActRequest = ps.length === 1 ? { action, pane: ps[0].id, id, ...extra } : { action, panes: ps.map((p) => p.id), ...extra };
      try {
        const res = await fleet.request(host, "POST", "/api/attention/act", body);
        if (!res.ok) err = (await res.json<Partial<ActResponse> & { error?: string }>().catch(() => null))?.error ?? `couldn't (${res.status})`;
      } catch (e) {
        err = String(e);
      }
    }),
  );
  return err;
}
