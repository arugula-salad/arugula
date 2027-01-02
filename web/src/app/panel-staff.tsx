// The agent panel's chief of staff tab (./panel.tsx) before there is one
// (Arugula #1341), and over its room when it needs starting again: what the
// chief of staff does, and Start, with a pick of the reader's machines that
// can run it: their own, online here and on a daemon that says it starts
// one (`features.chief_of_staff`), and the project's Cloud workspaces as one
// more entry, the default only when it's the one (#2198: a browser-only
// person's box; a paused one offers Wake it). The default is the machine
// the page is on (a daemon's own page), if it can.
//
// Start calls `start_agent {character: "cos", project}` on that machine
// (Arugula #1907: its character's row, found or made; `recipe:
// "chief-of-staff"` beside it is the same, for a daemon from before), over
// the page's own connection to it (`POST /api/mcp/call`, as its owner,
// #2863), which starts the agent block and makes it the lead of
// the reader's staff room. Leading it needs the machine's `threads.read`
// over the reader's DMs (the staff room is one): without it the start goes
// on and the lead doesn't, so the tab asks for it first, on a card here,
// never in chat. Once started, the staff room is read from the hub and the
// tab is the room's, with its head (#1342). While the room's chief of staff
// is asleep, the same pick and start move it to another machine (StaffMove,
// #1453), and while no session leads the room, start one there (#1472).
// While it runs, Restart (#1500), in the tab's ⋯ (#1793), starts a new one
// on the machine it runs on, after one confirm: start_agent there closes the lead's block on its own
// machine before the new one opens and hands it the lead, and the new one
// carries on from the machine's notes (`~/.chief-of-staff/`), so the page
// closes nothing and sends no handoff.

import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { call, chat } from "../shared/chat-store";
import { charactersOf, COS, learnVoice, subscribeCharacters, voiceChoices } from "../shared/characters";
import { platformFetch } from "../shared/maintenance";
import { Button } from "../shared/kit/button";
import { Surface } from "../shared/kit/surface";
import { useSubscribe } from "../shared/ui/hooks";
import type { MenuItem } from "../shared/ui/menu";
import type { Fleet } from "../shell/fleet";
import { directory } from "../shell/hosts";
import { shortHost } from "../shell/fleet-model";
import { CloudAsleep } from "../shell/ui/cloud-asleep";
import { staffSpots, type StaffSpot } from "../shell/fleet-overview";
import { session } from "../platform/session";
import { names } from "../platform/links";
import { follow, pathOf } from "../platform/router";
import { PERSONAL, ownerKey } from "../platform/owners";
import { cosMissing, cosNeeds, liveNeed, needLabel, needList, TEAM_PROJECT_GRANTS, type Grant, type NeedGrant, type Role } from "../platform/settings/grants";
import { Toggle } from "../shared/kit/field";
import { CopyText } from "../shared/ui/copy";
import { ownMachine, tauriInvoke } from "../shared/desktop";

/** What `start_agent` answers through `/api/mcp/call`: a tool's result. */
interface ToolResult {
  isError?: boolean;
  content?: { type: string; text?: string }[];
  /** start_agent's: whether its chief of staff leads, and why not (Arugula #2426). */
  structuredContent?: { chief_of_staff?: { lead?: boolean; lead_why?: string } | null } | null;
}

/** Start the chief of staff on `host` in `project`, or say why it didn't:
 * why it doesn't lead, when it started but doesn't (Arugula #2426). */
async function startOn(fleet: Fleet, host: string, project: string, keep = false): Promise<string | undefined> {
  // `keep` (Arugula #2450): one already running there is the answer, not replaced.
  const res = await fleet.request(host, "POST", "/api/mcp/call", {
    tool: "start_agent",
    arguments: { agent: "claude", character: "cos", recipe: "chief-of-staff", project, prompt: "", ...(keep ? { keep } : {}) },
    client: "Overview",
  });
  const v = await res.json<ToolResult & { error?: string }>().catch(() => null);
  if (!res.ok || !v) throw new Error(v?.error ?? `${shortHost(host)} didn't start it (${res.status})`);
  if (v.isError) throw new Error((v.content ?? []).map((c) => c.text ?? "").join(" ").trim() || "it didn't start");
  const chief = v.structuredContent?.chief_of_staff;
  if (chief?.lead === false) return `Your chief of staff started on ${shortHost(host)}, but couldn't lead this room${chief.lead_why ? ` (${chief.lead_why})` : ""}. It tries again on its first turn; if nothing leads by then, press Start again.`;
  return undefined;
}

/** How long after a start from this page its room's lead may still be on
 * its way (Arugula #2419): the room can be listed before control names its
 * lead, even while start_agent is still answering, and Start over it then
 * would start a second one. */
export const LEAD_GRACE_MS = 30_000;

/** When this page last started a chief of staff, by the tab's project:
 * Infinity while its grants are given and start_agent answers. */
const startedAt = new Map<string, number>();
/** Why this page's last start there failed, kept past the Start card: its
 * grant announced in the staff room lists the room before start_agent
 * answers, and the tab is the room's by the time it fails (#2419). */
const failedWhy = new Map<string, string>();
/** Why the chief of staff this page started doesn't lead (Arugula #2426),
 * said once its grace is over and nothing leads. */
const unledWhy = new Map<string, string>();
const startsHeard = new Set<() => void>();

/** A start begun (Infinity), done (now) or failed (null, with why). */
function markStart(project: string, at: number | null, why?: string, unled?: string) {
  if (unled) unledWhy.set(project, unled);
  else unledWhy.delete(project);
  if (at === null) startedAt.delete(project);
  else startedAt.set(project, at);
  if (why) failedWhy.set(project, why);
  else failedWhy.delete(project);
  for (const fn of startsHeard) fn();
}

/** Hear this page's starts begin, end and fail. */
export const subscribeStarts = (fn: () => void): (() => void) => (startsHeard.add(fn), () => void startsHeard.delete(fn));

/** Why this page's last start of `project`'s chief of staff failed, or why the one it started doesn't lead (Arugula #2426), until the next begins. */
export const startFailed = (project: string): string | undefined => failedWhy.get(project) ?? unledWhy.get(project);

/** Whether this page is starting `project`'s chief of staff, or started it within the grace. */
export const justStarted = (project: string, now = Date.now()): boolean => now - (startedAt.get(project) ?? -Infinity) < LEAD_GRACE_MS;

/** The reader's grants (`GET /api/grants`), over their control session. */
async function grants(): Promise<Grant[]> {
  const r = await platformFetch("/api/grants", { credentials: "same-origin" });
  if (!r.ok) throw new Error(`couldn't read your grants (${r.status})`);
  return ((await r.json()) as { grants: Grant[] }).grants;
}

/** A grant Start gives the machine it starts on: a power over the reader's
 * DMs (`account`) or over the project. */
type StaffGrant = NeedGrant;

/** Give `machine` each of `give`, as the reader (`POST /api/grants`, which
 * control caps at what they hold): the machine never grants itself. */
async function giveAll(machine: string, give: StaffGrant[]): Promise<void> {
  for (const { power, scope } of give) {
    const r = await platformFetch("/api/grants", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ daemon: machine, power, scope }) });
    if (!r.ok) throw new Error(((await r.json().catch(() => ({}))) as { error?: string }).error ?? `couldn't allow it (${r.status})`);
  }
}

/** Take back one grant, as the reader (`POST /api/grants/{id}/revoke`). */
async function revoke(g: Grant): Promise<void> {
  const r = await platformFetch(`/api/grants/${encodeURIComponent(g.id)}/revoke`, { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: "{}" });
  if (!r.ok) throw new Error(((await r.json().catch(() => ({}))) as { error?: string }).error ?? `couldn't switch it off (${r.status})`);
}

/** The reader's role in `project`: a team's, or none (their own). */
function roleIn(project: string): Role | undefined {
  const role = session.project(project)?.team?.role;
  return role === "owner" || role === "editor" || role === "viewer" ? role : undefined;
}

type Step = { at: "idle" } | { at: "confirm"; spot: StaffSpot } | { at: "starting" } | { at: "grant"; spot: StaffSpot; grants: StaffGrant[] } | { at: "failed"; why: string };

/** Whether Start asks for the project's grants: a personal project's
 * always, a team's while `TEAM_PROJECT_GRANTS` says so. */
function asksProject(project: string): boolean {
  const p = session.project(project);
  return TEAM_PROJECT_GRANTS || (p !== undefined && ownerKey(p) === PERSONAL);
}

/** Starting the chief of staff from the tab: where it can run, the one
 * chosen, and how the start stands. `except` is a machine left out (the
 * one it's asleep on, #1453). */
function useStaffStart(project: string, fleet: Fleet, hostedIn: (id: string | undefined) => string | undefined, except?: string, only?: string) {
  useSubscribe((fn) => fleet.subscribe(fn));
  useSubscribe((fn) => directory.subscribe(fn));
  const spots = staffSpots(fleet.list, { project, here: directory.home, features: (n) => fleet.clientOf(n)?.features, hostedIn });
  const can = spots.can.filter((s) => s.name !== except && (only === undefined || s.name === only));
  const cannot = spots.cannot.filter((c) => c.name !== except && (only === undefined || c.name === only));
  const asleep = spots.asleep.filter((b) => b.name !== except && (only === undefined || b.name === only));
  // A lone Cloud workspace is the pick, as in staffSpots (#2198).
  const pick = only !== undefined ? (can[0]?.name ?? null) : spots.pick !== except ? spots.pick : ((can.find((s) => !s.cloud) ?? (can.length === 1 ? can[0] : undefined))?.name ?? null);
  const [chosen, setChosen] = useState<string | null>(null);
  const [step, setStep] = useState<Step>({ at: "idle" });
  const on = can.find((s) => s.name === (chosen ?? pick)) ?? null;

  async function start(spot: StaffSpot, ask = true) {
    setStep({ at: "starting" });
    try {
      // It needs the machine's grants over your DMs, where it leads its
      // room, and over the project it starts in, which it reads and writes
      // as you (Arugula #1944): all of them, its template's (#2189), asked
      // here on one card before it starts. One its owner switched off
      // stays off.
      if (ask && spot.id) {
        const missing = cosMissing(await grants(), spot.id, asksProject(project) ? project : "", roleIn(project));
        if (missing.length) return setStep({ at: "grant", spot, grants: missing });
      }
      markStart(project, Infinity);
      let unled: string | undefined;
      try {
        unled = await startOn(fleet, spot.name, project);
      } catch (e) {
        markStart(project, null, (e as Error).message);
        throw e;
      }
      markStart(project, Date.now(), undefined, unled);
      // The hub's staff room, with its lead: the tab becomes it, and its head
      // says "none" if the lead didn't take (its first turn tries again).
      await chat.staffRoom(project);
      setStep({ at: "idle" });
    } catch (e) {
      setStep({ at: "failed", why: (e as Error).message });
    }
  }

  async function allow(spot: StaffSpot, give: StaffGrant[]) {
    setStep({ at: "starting" });
    markStart(project, Infinity);
    try {
      await giveAll(spot.id ?? "", give);
    } catch (e) {
      markStart(project, null, (e as Error).message);
      return setStep({ at: "failed", why: (e as Error).message });
    }
    await start(spot, false);
  }

  return { project, can, cannot, asleep, on, step, setChosen, setStep, start, allow };
}
type StaffStarting = ReturnType<typeof useStaffStart>;

const label = (s: StaffSpot) => `${shortHost(s.name)}${s.here ? " (this computer)" : s.cloud ? " (Cloud workspace)" : ""}`;

/** The machine to run it on (a pick of several, or the one) and the button that starts it there. */
function StaffGo({ s, go }: { s: StaffStarting; go: string }) {
  const { can, on, step } = s;
  const busy = step.at === "starting";
  return (
    <p>
      {can.length > 1 ? (
        <label>
          <span class="dim">Run it on</span>{" "}
          <select class="field" value={on?.name ?? ""} disabled={busy} data-ov-staff-machine onChange={(e) => s.setChosen(e.currentTarget.value || null)}>
            {!on && <option value="">Pick a machine</option>}
            {can.map((x) => (
              <option key={x.name} value={x.name}>
                {label(x)}
              </option>
            ))}
          </select>
        </label>
      ) : (
        <span class="dim" data-ov-staff-machine-one>
          On {label(can[0])}
        </span>
      )}{" "}
      <Button kind="primary" disabled={!on || busy || step.at === "grant"} data-ov-staff-go onClick={() => on && void s.start(on)}>
        {busy ? "Starting…" : go}
      </Button>
    </p>
  );
}

/** Machines › Add a machine, in `project`. */
const addMachine = (project: string) => pathOf({ page: "machines", project, at: { at: "machines", add: true } }, names);

/** A Cloud workspace's project and id, by its machine's id. */
export type WorkspaceOf = (machine: string | undefined) => { project: string; workspace: string } | undefined;

/** A Cloud workspace of the project's whose box is paused, when nothing
 * else can run it (#2198): it only needs waking. Once its daemon is back,
 * the fleet dials it, it's a spot and Start shows in place of this. The
 * line and its Wake it are Your work's too (CloudAsleep, #2208). */
function StaffAsleep({ name, id, workspaceOf }: { name: string; id?: string; workspaceOf?: WorkspaceOf }) {
  return <CloudAsleep name={name} workspace={workspaceOf?.(id)} tag="ov-staff" />;
}

/** None of the reader's machines can run it, and the ones left out and why;
 * a paused Cloud workspace, to wake. */
function StaffCannot({ s, workspaceOf }: { s: StaffStarting; workspaceOf?: WorkspaceOf }) {
  return (
    <>
      {s.can.length === 0 && s.asleep.map((b) => <StaffAsleep key={b.name} name={b.name} id={b.id} workspaceOf={workspaceOf} />)}
      {/* Or add one (Arugula #2200): this computer, or one in the cloud with nothing to install. */}
      {s.can.length === 0 && s.asleep.length === 0 && (
        <p class="dim" data-ov-staff-none>
          None of your machines can run it now: start one that's online here, on the newest Arugula, or{" "}
          <a href={addMachine(s.project)} data-ov-staff-add onClick={(e) => follow(e, addMachine(s.project))}>
            add a machine
          </a>
          .
        </p>
      )}
      {s.cannot.length > 0 && (
        <p class="dim" data-ov-staff-cannot>
          Not listed: {s.cannot.map((c) => `${shortHost(c.name)} (${c.why})`).join(", ")}.
        </p>
      )}
    </>
  );
}

/** A question on a card: its words and two buttons. A `list` (what a grant
 * card gives) folds, with `why`, behind a closed "What it can do" (Arugula
 * #2420): the card is one line and its buttons. */
function Ask({ label, title, why, list, yes, no, ...data }: { label: string; title: string; why: string; list?: string[]; yes: [string, () => void, string]; no: [string, () => void, string] } & { [d: `data-${string}`]: unknown }) {
  return (
    <Surface kind="card" role="group" aria-label={label} {...data}>
      <p>
        <b>{title}</b>
      </p>
      {list ? (
        <details class="agent-can" data-ov-staff-what>
          <summary>What it can do</summary>
          <ul data-ov-staff-gives>
            {list.map((l) => (
              <li key={l}>{l}</li>
            ))}
          </ul>
          <p class="dim">{why}</p>
        </details>
      ) : (
        <p class="dim">{why}</p>
      )}
      <p>
        <Button kind="primary" {...{ [yes[2]]: "" }} onClick={yes[1]}>
          {yes[0]}
        </Button>{" "}
        <Button {...{ [no[2]]: "" }} onClick={no[1]}>
          {no[0]}
        </Button>
      </p>
    </Surface>
  );
}

/** Where a grant reaches, in words. */
const whereOf = (g: StaffGrant, project: string) => (g.scope.kind === "project" ? (session.project(project)?.name ?? "this project") : "your DMs");

/** The grant card's one line (Arugula #2420): what it does in the project it
 * starts in (reads and posts, when that's all it asks there), or only talks
 * with you in your DMs when the project's are given already, and from
 * which machine. */
function grantTitle(machine: string, grants: StaffGrant[], project: string): string {
  const here = grants.filter((g) => g.scope.kind === "project");
  const what = here.length === 0 ? "talks with you in your DMs" : here.every((g) => g.power.startsWith("threads.")) ? `reads and posts in ${whereOf(here[0]!, project)} as you` : `works in ${whereOf(here[0]!, project)} as you`;
  return `Your chief of staff ${what}, from ${shortHost(machine)}.`;
}

/** Each grant the card gives, in words: exactly what Allow makes. */
function grantList(grants: StaffGrant[], project: string): string[] {
  return needList(grants, (g) => whereOf(g, project));
}

function grantWhy(grants: StaffGrant[]): string {
  const dms = grants.some((g) => g.scope.kind === "account");
  const here = grants.some((g) => g.scope.kind === "project");
  const words: Record<string, string> = { threads: "threads", issues: "issues", docs: "Docs", boards: "boards" };
  const kinds = [...new Set(grants.filter((g) => g.scope.kind === "project").map((g) => words[g.power.split(".")[0]!] ?? g.power))];
  const list = kinds.length > 1 ? `${kinds.slice(0, -1).join(", ")} and ${kinds[kinds.length - 1]}` : (kinds[0] ?? "");
  const what = [here && `It works with this project's ${list} as your agent.`, dms && "It talks with you in a room only you and your agents read, one of your DMs."].filter(Boolean).join(" ");
  return `${what} Switch any of them off under its ⋯, Permissions.`;
}

/** The card asking for the machine's grant, and why a start failed. */
function StaffAfter({ s }: { s: StaffStarting }) {
  const { step } = s;
  return (
    <>
      {step.at === "grant" && (
        <Ask
          label="Allow it"
          data-ov-staff-grant={step.spot.name}
          title={grantTitle(step.spot.name, step.grants, s.project)}
          list={grantList(step.grants, s.project)}
          why={grantWhy(step.grants)}
          yes={["Start", () => void s.allow(step.spot, step.grants), "data-ov-staff-allow"]}
          no={["Not now", () => s.setStep({ at: "idle" }), "data-ov-staff-not-now"]}
        />
      )}
      {step.at === "confirm" && (
        <Ask
          label="Restart it"
          data-ov-staff-confirm={step.spot.name}
          title="Restart your chief of staff?"
          why={`Its turn stops; the new one carries on from its notes on ${shortHost(step.spot.name)}.`}
          yes={["Restart", () => void s.start(step.spot), "data-ov-staff-restart-go"]}
          no={["Cancel", () => s.setStep({ at: "idle" }), "data-ov-staff-restart-cancel"]}
        />
      )}
      {step.at === "failed" && (
        <p role="alert" data-ov-staff-failed>
          {step.why}
        </p>
      )}
    </>
  );
}

/** The tab's body with no staff room yet. A personal project's chief of
 * staff is the one for all of the person's personal projects (Arugula
 * #1909): one home, started from any of them. */
export function StaffStart({ project, fleet, hostedIn, workspaceOf }: { project: string; fleet: Fleet; hostedIn: (id: string | undefined) => string | undefined; workspaceOf?: WorkspaceOf }) {
  useSubscribe((fn) => session.subscribe(fn));
  const s = useStaffStart(project, fleet, hostedIn);
  const p = session.project(project);
  const personal = p !== undefined && ownerKey(p) === PERSONAL;
  return (
    <div data-ov-staff-start>
      <h3>Meet your chief of staff</h3>
      <p class="dim" data-ov-staff-about>
        It's your way into Arugula: the agent you talk to the whole time, about anything in {personal ? "your personal projects" : "this project"}. It keeps up with the boards and threads and tells you what needs you. From here you zoom in, through the Overview, a board, an agent, down to a running terminal you can take over. It runs on one of your machines and wakes when something happens.
      </p>
      {s.can.length > 0 && <StaffGo s={s} go="Start" />}
      <StaffCannot s={s} workspaceOf={workspaceOf} />
      <StaffAfter s={s} />
    </div>
  );
}

/** Claude Code on a machine, as its `GET /api/agents/adapters` says
 * (Arugula #2450): found, and signed in. Undefined from a daemon from before. */
type ClaudeCode = { found: boolean; signed_in: boolean };

/** Its adapter's entry there: `state` no_node when there's no Node 20+ it
 * runs on (`node`: the one there is, too old), and Claude Code's own. */
type ClaudeAdapter = { state?: string; node?: string | null; claude?: ClaudeCode };

async function claudeCodeOn(fleet: Fleet, host: string): Promise<ClaudeAdapter | undefined> {
  const res = await fleet.request(host, "GET", "/api/agents/adapters");
  const v = await res.json<{ adapters?: ({ kind?: string } & ClaudeAdapter)[] }>().catch(() => null);
  return v?.adapters?.find((a) => a.kind === "claude");
}

/** A start's failure that's Claude Code not there or not signed in, as the
 * daemon says it (#2426's and #2080's words, and #379's login). */
/** A start the machine refused as not its owner's (authz.rs' words). In
 * the app that's a channel that came through control's relay, which a
 * join's remote input off holds to watching (#2320), not the app's own
 * (#2444): a backstop tries again, quietly, for `OWNER_SETTLES_MS`. */
const notOwnerYet = (why: string) => why.includes("only the owner can do that");
const OWNER_SETTLES_MS = 10_000;
/** How long, in the app, a start waits for the app to name this machine its
 * own (`ownMachine`), so the page reaches it as one of its windows. */
const OWN_WAIT_MS = 15_000;
/** Since when this page has waited so, by project. */
const ownSince = new Map<string, number>();
/** Since when this page's starts of a project were refused so. */
const refusedSince = new Map<string, number>();

/** A start's failure that's no Node 20+ for the adapter (#2426's words). */
const nodeNotReady = (why: string) => /needs Node \d+\+/.test(why);

const claudeNotReady = (why: string) => /Claude Code isn't installed|claude: (command )?not found|not logged in|\/login|authenticat/i.test(why);

/** How often First run v2 asks again whether Claude Code is ready: a file
 * read on the daemon, so often enough that it starts soon after. */
const RECHECK_MS = 3_000;
/** How often it starts again when only the start can say (a daemon from
 * before #2450's readout). */
const RETRY_MS = 20_000;

/** The windows' shared word that one of them is starting `project`'s chief
 * of staff (Arugula #2450): two app windows, or a reload mid-start, start
 * one between them. A stamp kept for the lead's grace. */
const stampKey = (project: string) => `arugula.firstrun.v2.start.${project}`;
const stampedAt = (project: string): number => Number(globalThis.localStorage?.getItem(stampKey(project)) ?? 0) || 0;
function stamp(project: string, at: number | null) {
  try {
    if (at === null) localStorage.removeItem(stampKey(project));
    else localStorage.setItem(stampKey(project), String(at));
  } catch {
    // No storage: this page's own guard is still there.
  }
}

/** `run` in one window at a time, where the webview has Web Locks; else
 * now. False when another window holds it. */
async function alone(project: string, run: () => Promise<void>): Promise<boolean> {
  const locks = (globalThis.navigator as Navigator | undefined)?.locks;
  if (!locks) return (await run(), true);
  return locks.request(stampKey(project), { ifAvailable: true }, async (lock) => !!lock && (await run(), true));
}

type Auto = { at: "starting" } | { at: "claude"; found: boolean } | { at: "node"; has?: string } | { at: "failed"; why: string };

/** First run v2's start (Arugula #2450): with no chief of staff leading the
 * staff room, it starts by itself, once, on the machine Start would pick:
 * the grants Start's card would ask for given as the reader with no card,
 * then start_agent. While Claude Code isn't installed or signed in there,
 * one plain step says what to do, and it asks again every few seconds,
 * starting the moment it's ready. `waiting`: a start's lead on its way. */
export function StaffAuto({ project, fleet, hostedIn, workspaceOf, waiting }: { project: string; fleet: Fleet; hostedIn: (id: string | undefined) => string | undefined; workspaceOf?: WorkspaceOf; waiting?: boolean }) {
  const s = useStaffStart(project, fleet, hostedIn);
  const [auto, setAuto] = useState<Auto>({ at: "starting" });
  const [tick, setTick] = useState(0);
  const spot = s.on;
  const held = () => waiting || justStarted(project);
  useEffect(() => {
    if (!spot) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const again = (ms: number) => void (live && (timer = setTimeout(() => live && setTick((n) => n + 1), ms)));
    // This page's start, its lead on its way: looked at again shortly.
    if (held()) return (again(2_000), () => void ((live = false), clearTimeout(timer)));
    // This page started one and nothing leads after its grace: why, and
    // the person's Try again, never a second start by itself.
    if (startedAt.has(project)) {
      setAuto({ at: "failed", why: startFailed(project) ?? "Your chief of staff started, but nothing leads this room yet." });
      return;
    }
    const go = async () => {
      // Another window's start, or this one's before a reload: its room is
      // read again until its lead is named or its grace is over.
      const other = Date.now() - stampedAt(project);
      if (other < LEAD_GRACE_MS) {
        void chat.staffRoom(project).catch(() => {});
        return again(Math.min(2_000, LEAD_GRACE_MS - other));
      }
      // In the app, its own machine once the app names it (#2444): a
      // channel through the relay is held to watching by the join (#2320).
      if (tauriInvoke() && spot.id && !spot.cloud && !(await ownMachine(spot.id))) {
        const since = ownSince.get(project) ?? (ownSince.set(project, Date.now()), Date.now());
        if (Date.now() - since < OWN_WAIT_MS) return again(500);
      }
      if (!live) return;
      // Whether Claude Code and its Node are ready, and which grants are missing, at once.
      const [adapter, have] = await Promise.all([claudeCodeOn(fleet, spot.name).catch(() => undefined), spot.id ? grants() : Promise.resolve([])]);
      if (!live) return;
      const claude = adapter?.claude;
      if (claude && !claude.signed_in) {
        setAuto({ at: "claude", found: claude.found });
        return again(RECHECK_MS);
      }
      // No Node 20+ for the adapter its start installs (#2426).
      if (adapter?.state === "no_node") {
        setAuto({ at: "node", has: adapter.node ?? undefined });
        return again(RECHECK_MS);
      }
      stamp(project, Date.now());
      setAuto({ at: "starting" });
      markStart(project, Infinity);
      try {
        const missing = spot.id ? cosMissing(have, spot.id, asksProject(project) ? project : "", roleIn(project)) : [];
        if (missing.length) await giveAll(spot.id ?? "", missing);
        const unled = await startOn(fleet, spot.name, project, true);
        refusedSince.delete(project);
        markStart(project, Date.now(), undefined, unled);
        await chat.staffRoom(project);
      } catch (e) {
        const why = (e as Error).message;
        stamp(project, null);
        markStart(project, null, why);
        if (!live) return;
        // Only another start can say when it's ready now: seldom.
        if (notOwnerYet(why) && Date.now() - (refusedSince.get(project) ?? (refusedSince.set(project, Date.now()), Date.now())) < OWNER_SETTLES_MS) {
          setAuto({ at: "starting" });
          again(RECHECK_MS);
        } else if (nodeNotReady(why)) {
          setAuto({ at: "node", has: /which has (v[\d.]+)/.exec(why)?.[1] });
          again(adapter ? RECHECK_MS : RETRY_MS);
        } else if (claudeNotReady(why)) {
          setAuto({ at: "claude", found: !/isn't installed|not found/i.test(why) });
          again(RETRY_MS);
        } else setAuto({ at: "failed", why });
      }
    };
    void alone(project, go).then(
      (ran) => ran || again(2_000),
      () => again(RECHECK_MS),
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [spot?.name, tick]);
  if (!spot) {
    // No machine of the reader's can run it yet (the fleet still dialling
    // this one), or none can.
    return s.can.length === 0 && (s.cannot.length > 0 || s.asleep.length > 0) ? (
      <div data-ov-staff-auto="none">
        <StaffCannot s={s} workspaceOf={workspaceOf} />
      </div>
    ) : (
      <p class="dim" data-ov-staff-auto="waiting">
        Getting your chief of staff ready…
      </p>
    );
  }
  if (auto.at === "claude") return <NeedsClaude found={auto.found} on={spot} />;
  if (auto.at === "node") return <NeedsNode has={auto.has} on={spot} />;
  if (auto.at === "failed")
    return (
      <div data-ov-staff-auto="failed">
        <p role="alert" data-ov-staff-failed>
          {auto.why}
        </p>
        <p>
          <Button data-ov-staff-retry onClick={() => (markStart(project, null), setAuto({ at: "starting" }), setTick((n) => n + 1))}>
            Try again
          </Button>
        </p>
      </div>
    );
  return (
    <p class="dim" data-ov-staff-auto="starting">
      Starting your chief of staff on {label(spot)}…
    </p>
  );
}

/** Claude Code's one install command (#2080's words). */
export const CLAUDE_INSTALL = "curl -fsSL https://claude.ai/install.sh | bash";

/** First run v2's one step while Claude Code isn't ready (Arugula #2450):
 * what to run, in a terminal on the machine it starts on, and no button:
 * it starts by itself once Claude Code is signed in. Onboarding doesn't
 * install Claude Code. */
function NeedsClaude({ found, on }: { found: boolean; on: StaffSpot }) {
  const where = on.here ? "this computer" : shortHost(on.name);
  return (
    <div data-ov-staff-auto="claude" data-ov-staff-claude={found ? "sign-in" : "install"}>
      <h3>{found ? "You need to sign in to Claude Code, then come back here" : "You need Claude Code: install it, sign in, then come back here"}</h3>
      <p class="dim">Your chief of staff runs on Claude Code, on {where}. In a terminal there:</p>
      <ol>
        {!found && (
          <li>
            Install it: <CopyText text={CLAUDE_INSTALL} data-ov-staff-claude-install />
          </li>
        )}
        <li>
          Sign in: run <CopyText inline text="claude" data-ov-staff-claude-login /> and sign in when it asks (or type <code>/login</code>).
        </li>
      </ol>
      <p class="dim">Your chief of staff starts by itself once Claude Code is ready.</p>
    </div>
  );
}

/** The same step while there's no Node 20+ for Claude Code's adapter
 * (Arugula #2450, #2426's words): install it, and it starts by itself. */
function NeedsNode({ has, on }: { has?: string; on: StaffSpot }) {
  const where = on.here ? "this computer" : shortHost(on.name);
  return (
    <div data-ov-staff-auto="node">
      <h3>You need Node: install it, then come back here</h3>
      <p class="dim">
        Your chief of staff runs Claude Code through an adapter that needs Node 20 or newer on {where}
        {has ? `, which has ${has}` : ""}. In a terminal there:
      </p>
      <ol>
        <li>
          Install it: <CopyText text="mise use -g node@22" data-ov-staff-node-install />, or from nodejs.org.
        </li>
      </ol>
      <p class="dim">Your chief of staff starts by itself once Node is there.</p>
    </div>
  );
}

/** Over the staff room while its chief of staff is asleep, its machine
 * offline or gone (Arugula #1453): Run it on another machine, on one the
 * reader picks as Start does. start_agent there moves it: the one that led
 * is told to stand down (or stopped, a hosted one), so the room keeps one
 * lead, and the room's head follows it there. With no lead at all
 * (`asleepOn` absent, #1472), the same pick starts one, and every state of
 * the tab has a way to start it. */
export function StaffMove({ project, fleet, hostedIn, workspaceOf, asleepOn, waiting }: { project: string; fleet: Fleet; hostedIn: (id: string | undefined) => string | undefined; workspaceOf?: WorkspaceOf; asleepOn?: string; waiting?: boolean }) {
  const s = useStaffStart(project, fleet, hostedIn, asleepOn);
  useSubscribe(subscribeStarts);
  // Its lead on its way (#2419): nothing to offer, unless it's this card's own start.
  if (waiting && s.step.at === "idle") return null;
  // A start that failed after the tab became the room says why here (#2419).
  const failed = s.step.at === "idle" ? startFailed(project) : undefined;
  return (
    <Surface kind="card" data-ov-staff-move={asleepOn ?? ""} data-ov-staff-lead={asleepOn ? "asleep" : "none"}>
      {asleepOn ? (
        <p class="dim">Nothing hears what you write here while it's asleep. Run it on another machine and it moves there; the one on {shortHost(asleepOn)} stands down.</p>
      ) : (
        <p class="dim">No chief of staff leads this room, so nothing hears what you write here. Start one on a machine of yours.</p>
      )}
      {s.can.length > 0 && <StaffGo s={s} go={asleepOn ? "Run it on another machine" : "Start"} />}
      <StaffCannot s={s} workspaceOf={workspaceOf} />
      {failed && (
        <p role="alert" data-ov-staff-failed>
          {failed}
        </p>
      )}
      <StaffAfter s={s} />
    </Surface>
  );
}

/** Restart (Arugula #1500), in the chief of staff's ⋯ while it runs on
 * `runsOn` (#1793): to pick up a new recipe. Only if that machine can start
 * one; the start is Start's, grant check and all, and a failed one says why
 * (the tab then offers Start, as with no lead). `item` goes in the ⋯ and
 * `card`, its confirm and what follows, over the room. */
export function useStaffRestart(project: string, fleet: Fleet, hostedIn: (id: string | undefined) => string | undefined, runsOn: string | undefined): { item: MenuItem | null; card: ComponentChildren } {
  // On no machine, none: `only` names one no spot has.
  const s = useStaffStart(project, fleet, hostedIn, undefined, runsOn ?? "");
  const busy = s.step.at === "starting";
  const item: MenuItem | null =
    runsOn && s.on
      ? {
          label: busy ? "Restarting…" : "Restart",
          hint: `A new chief of staff on ${shortHost(runsOn)}, carrying on from its notes`,
          disabled: s.step.at !== "idle" && s.step.at !== "failed",
          run: () => s.setStep({ at: "confirm", spot: s.on! }),
        }
      : null;
  const card =
    runsOn && s.step.at !== "idle" ? (
      <div data-ov-staff-restart={runsOn}>
        <StaffAfter s={s} />
      </div>
    ) : null;
  return { item, card };
}

/** Voice (Arugula #2008), in the chief of staff's ⋯ once the reader's own
 * has a row: the voice it speaks with on a call, its template's or one its
 * owner picks. Control keeps the pick (`PUT /api/characters/{id}/voice`);
 * `card` says why one didn't take. */
export function useStaffVoice(project: string): { item: MenuItem | null; card: ComponentChildren } {
  useSubscribe(subscribeCharacters);
  const [failed, setFailed] = useState<string | null>(null);
  const row = charactersOf(project).find((r) => r.mine && r.template === COS && r.id);
  if (!row) return { item: null, card: null };
  const pick = async (voice: string | null) => {
    setFailed(null);
    try {
      const r = await call<{ voice: string | null }>("PUT", `/api/characters/${encodeURIComponent(row.id)}/voice`, { voice });
      learnVoice(project, row.id, r.voice);
    } catch (e) {
      setFailed(`Its voice didn't change: ${(e as Error).message}`);
    }
  };
  const item: MenuItem = {
    label: "Voice",
    id: "staff-voice",
    submenu: voiceChoices(row).map((c) => ({ label: c.label, checked: c.checked, run: () => void pick(c.pick), attrs: { "data-ov-staff-voice": c.pick ?? "" } })),
  };
  const card = failed ? (
    <p role="alert" data-ov-staff-voice-failed>
      {failed}
    </p>
  ) : null;
  return { item, card };
}

/** The line that confirms a switch turned off: whom it's taken from. The
 * grant is the machine's, so a board lead or an issue agent there loses
 * it as well as the chief of staff. */
export function offLine(n: NeedGrant, host: string, where: string): string {
  const what = needLabel(n.power, where).replace(/^./, (c) => c.toLowerCase());
  return `Switch off "${what}" for all of ${host}'s agents? Its chief of staff, board leads and issue agents there all lose it.`;
}

/** Its grants (Arugula #2189), in the chief of staff's ⋯ while it runs on
 * `runsOn`: Permissions, one switch for each grant its template needs on
 * that machine, over your DMs and this project. Off takes the grant back,
 * on gives it again, each as the reader. While it runs without some it
 * needs that were never given (started by an agent, #2168), the tab asks
 * for them on Start's own card. A chief of staff holds what its owner
 * gives its machine (control, #1929), so these are the machine's: the card
 * says so, and switching one off first names who else loses it, in one
 * line to confirm. Settings shows them too. */
export function useStaffGrants(project: string, fleet: Fleet, hostedIn: (id: string | undefined) => string | undefined, runsOn: string | undefined): { item: MenuItem | null; card: ComponentChildren } {
  const s = useStaffStart(project, fleet, hostedIn, undefined, runsOn ?? "");
  const machine = runsOn && s.on?.id ? s.on.id : "";
  const [have, setHave] = useState<{ machine: string; grants: Grant[] } | null>(null);
  const [open, setOpen] = useState(false);
  const [later, setLater] = useState(false);
  // The grant whose switch was turned off, waiting for its confirm.
  const [off, setOff] = useState<NeedGrant | null>(null);
  const [busy, setBusy] = useState("");
  const [err, setErr] = useState("");
  // Read quietly on its own: a failed read says so only once the reader acts.
  const load = (m: string, said = false) =>
    grants().then(
      (g) => setHave({ machine: m, grants: g }),
      (e: Error) => said && setErr(e.message),
    );
  useEffect(() => {
    if (machine) void load(machine);
  }, [machine]);
  if (!machine || !runsOn) return { item: null, card: null };
  const all = have?.machine === machine ? have.grants : null;
  const scoped = asksProject(project) ? project : "";
  const role = roleIn(project);
  const act = async (key: string, run: () => Promise<void>) => {
    setErr("");
    setBusy(key);
    try {
      await run();
    } catch (e) {
      setErr((e as Error).message);
    }
    await load(machine, true);
    setBusy("");
  };
  const keyOf = (n: NeedGrant) => `${n.scope.kind === "project" ? "project" : "dms"}/${n.power}`;
  // On gives at once; off asks first: it's the machine's grant, so every
  // agent there loses it, never only the chief of staff.
  const turn = (n: NeedGrant, on: boolean) => {
    if (!all || busy) return;
    const live = liveNeed(all, machine, n);
    if (!on && live) return setOff(n);
    setOff(null);
    if (on && !live) void act(keyOf(n), () => giveAll(machine, [n]));
  };
  const switchOff = (n: NeedGrant) => {
    const live = all && liveNeed(all, machine, n);
    setOff(null);
    if (live) void act(keyOf(n), () => revoke(live));
  };
  const host = shortHost(runsOn);
  const projectName = session.project(project)?.name ?? "this project";
  const missing = all ? cosMissing(all, machine, scoped, role) : [];
  const item: MenuItem = {
    label: "Permissions",
    id: "staff-grants",
    hint: `What it may do on ${host}`,
    run: () => {
      setOpen(!open);
      setOff(null);
      if (!open) void load(machine, true);
    },
  };
  const asks =
    missing.length > 0 && !later ? (
      <Ask
        label="Allow it"
        data-ov-staff-needs={runsOn}
        title={grantTitle(runsOn, missing, project)}
        list={grantList(missing, project)}
        why={grantWhy(missing)}
        yes={["Allow", () => void act("allow", () => giveAll(machine, missing)), "data-ov-staff-allow"]}
        no={["Not now", () => setLater(true), "data-ov-staff-not-now"]}
      />
    ) : null;
  const panel = open ? (
    <Surface kind="card" role="group" aria-label="Permissions" data-ov-staff-grants={runsOn}>
      <p>
        <b>What your chief of staff may do</b>
      </p>
      <p class="dim" data-ov-staff-perms-scope>
        These are {host}'s grants, which your chief of staff acts with. Each applies to all of {host}'s agents in {projectName}, or in your DMs, not only to it: Settings shows them too.
      </p>
      {all === null ? (
        <p class="dim">Reading its grants…</p>
      ) : (
        <div data-ov-staff-perms>
          {cosNeeds(scoped, role).map((n) => (
            <p key={keyOf(n)} data-ov-staff-perm={keyOf(n)} aria-busy={busy === keyOf(n) || undefined}>
              <Toggle label={needLabel(n.power, whereOf(n, project))} on={!!liveNeed(all, machine, n)} onChange={(on) => turn(n, on)} />
            </p>
          ))}
        </div>
      )}
      {off && (
        <p data-ov-staff-perm-confirm={keyOf(off)}>
          {offLine(off, host, whereOf(off, project))}{" "}
          <Button kind="primary" data-ov-staff-perm-off onClick={() => switchOff(off)}>
            Switch off
          </Button>{" "}
          <Button data-ov-staff-perm-keep onClick={() => setOff(null)}>
            Keep it
          </Button>
        </p>
      )}
    </Surface>
  ) : null;
  const failed = err ? (
    <p role="alert" data-ov-staff-grants-failed>
      {err}
    </p>
  ) : null;
  const card =
    asks || panel || failed ? (
      <>
        {asks}
        {panel}
        {failed}
      </>
    ) : null;
  return { item, card };
}
