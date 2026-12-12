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
import { staffSpots, type StaffSpot } from "../shell/fleet-overview";
import { session } from "../platform/session";
import { names } from "../platform/links";
import { follow, pathOf } from "../platform/router";
import { PERSONAL, ownerKey } from "../platform/owners";
import { dmPowersMissing, projectPowersMissing, TEAM_PROJECT_GRANTS, type Grant } from "../platform/settings/grants";

/** What `start_agent` answers through `/api/mcp/call`: a tool's result. */
interface ToolResult {
  isError?: boolean;
  content?: { type: string; text?: string }[];
}

/** Start the chief of staff on `host` in `project`, or say why it didn't. */
async function startOn(fleet: Fleet, host: string, project: string): Promise<void> {
  const res = await fleet.request(host, "POST", "/api/mcp/call", {
    tool: "start_agent",
    arguments: { agent: "claude", character: "cos", recipe: "chief-of-staff", project, prompt: "" },
    client: "Overview",
  });
  const v = await res.json<ToolResult & { error?: string }>().catch(() => null);
  if (!res.ok || !v) throw new Error(v?.error ?? `${shortHost(host)} didn't start it (${res.status})`);
  if (v.isError) throw new Error((v.content ?? []).map((c) => c.text ?? "").join(" ").trim() || "it didn't start");
}

/** The reader's grants (`GET /api/grants`), over their control session. */
async function grants(): Promise<Grant[]> {
  const r = await platformFetch("/api/grants", { credentials: "same-origin" });
  if (!r.ok) throw new Error(`couldn't read your grants (${r.status})`);
  return ((await r.json()) as { grants: Grant[] }).grants;
}

/** A grant Start gives the machine it starts on: a power over the reader's
 * DMs (`account`) or over the project. */
interface StaffGrant {
  power: string;
  scope: { kind: "account" } | { kind: "project"; id: string };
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
      // Its lead needs the machine's conversation powers over your DMs, and
      // over the project it starts in, which it reads as you (Arugula #1944):
      // asked here, on one card, before it starts.
      if (ask && spot.id) {
        const have = await grants();
        const missing: StaffGrant[] = [
          ...dmPowersMissing(have, spot.id).map((power) => ({ power, scope: { kind: "account" as const } })),
          ...(asksProject(project) ? projectPowersMissing(have, spot.id, project) : []).map((power) => ({ power, scope: { kind: "project" as const, id: project } })),
        ];
        if (missing.length) return setStep({ at: "grant", spot, grants: missing });
      }
      await startOn(fleet, spot.name, project);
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
    try {
      for (const { power, scope } of give) {
        const r = await platformFetch("/api/grants", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ daemon: spot.id, power, scope }) });
        if (!r.ok) throw new Error(((await r.json().catch(() => ({}))) as { error?: string }).error ?? `couldn't allow it (${r.status})`);
      }
    } catch (e) {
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

/** How long a woken box has to come up before Wake it is offered again. */
const WAKE_WAIT_MS = 90_000;

/** A Cloud workspace of the project's whose box is paused, when nothing
 * else can run it (#2198): it only needs waking. Wake it opens the
 * workspace on control (`GET /api/projects/…/workspaces/hw_…`), which
 * wakes a paused box as its page does; once its daemon is back, the fleet
 * dials it, it's a spot and Start shows in place of this. A box control
 * won't wake (its maker past their box-hours, say) says why. */
function StaffAsleep({ name, id, workspaceOf }: { name: string; id?: string; workspaceOf?: WorkspaceOf }) {
  const [at, setAt] = useState<{ at: "idle" } | { at: "waking" } | { at: "failed"; why: string }>({ at: "idle" });
  const w = workspaceOf?.(id);
  useEffect(() => {
    if (at.at !== "waking") return;
    const t = setTimeout(() => setAt({ at: "failed", why: "It didn't wake in time. Try again in a moment." }), WAKE_WAIT_MS);
    return () => clearTimeout(t);
  }, [at.at]);
  async function wake() {
    if (!w) return;
    setAt({ at: "waking" });
    try {
      const r = await platformFetch(`/api/projects/${encodeURIComponent(w.project)}/workspaces/${encodeURIComponent(w.workspace)}`, { credentials: "same-origin" });
      const v = (await r.json().catch(() => ({}))) as { error?: string | null; state?: string };
      if (!r.ok) return setAt({ at: "failed", why: v.error ?? `couldn't wake it (${r.status})` });
      if (v.state === "failed") return setAt({ at: "failed", why: v.error ?? "It didn't wake." });
    } catch (e) {
      setAt({ at: "failed", why: (e as Error).message });
    }
  }
  return (
    <p data-ov-staff-asleep={name}>
      <span class="dim">{shortHost(name)}, your Cloud workspace, is asleep.</span>{" "}
      {w && (
        <Button disabled={at.at === "waking"} data-ov-staff-wake onClick={() => void wake()}>
          {at.at === "waking" ? "Waking…" : "Wake it"}
        </Button>
      )}
      {at.at === "failed" && (
        <>
          {" "}
          <span class="dim" data-ov-staff-wake-failed>
            {at.why}
          </span>
        </>
      )}
    </p>
  );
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

/** A question on a card: its words and two buttons. */
function Ask({ label, title, why, list, yes, no, ...data }: { label: string; title: string; why: string; list?: string[]; yes: [string, () => void, string]; no: [string, () => void, string] } & { [d: `data-${string}`]: unknown }) {
  return (
    <Surface kind="card" role="group" aria-label={label} {...data}>
      <p>
        <b>{title}</b>
      </p>
      {list && (
        <ul data-ov-staff-gives>
          {list.map((l) => (
            <li key={l}>{l}</li>
          ))}
        </ul>
      )}
      <p class="dim">{why}</p>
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

/** What the grant card asks: to read and post in the project it starts
 * in, or only in your DMs when the project's are given already. */
function grantTitle(spot: StaffSpot, grants: StaffGrant[], project: string): string {
  const where = grants.some((g) => g.scope.kind === "project") ? (session.project(project)?.name ?? "this project") : "your DMs";
  return `Let ${shortHost(spot.name)}'s chief of staff read and post in ${where}?`;
}

/** Each grant the card gives, in words: exactly what Allow makes. */
function grantList(grants: StaffGrant[], project: string): string[] {
  const name = session.project(project)?.name ?? "this project";
  return grants.map(({ power, scope }) => `${power === "threads.read" ? "Read" : "Post to"} threads in ${scope.kind === "project" ? name : "your DMs"} (${power})`);
}

function grantWhy(grants: StaffGrant[]): string {
  const dms = grants.some((g) => g.scope.kind === "account");
  const here = grants.some((g) => g.scope.kind === "project");
  const what = [here && "It reads and posts in this project's threads as your agent.", dms && "It talks with you in a room only you and your agents read, one of your DMs."].filter(Boolean).join(" ");
  return `${what} You can take it back in Settings.`;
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
          title={grantTitle(step.spot, step.grants, s.project)}
          list={grantList(step.grants, s.project)}
          why={grantWhy(step.grants)}
          yes={["Allow and start", () => void s.allow(step.spot, step.grants), "data-ov-staff-allow"]}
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

/** Over the staff room while its chief of staff is asleep, its machine
 * offline or gone (Arugula #1453): Run it on another machine, on one the
 * reader picks as Start does. start_agent there moves it: the one that led
 * is told to stand down (or stopped, a hosted one), so the room keeps one
 * lead, and the room's head follows it there. With no lead at all
 * (`asleepOn` absent, #1472), the same pick starts one, and every state of
 * the tab has a way to start it. */
export function StaffMove({ project, fleet, hostedIn, workspaceOf, asleepOn }: { project: string; fleet: Fleet; hostedIn: (id: string | undefined) => string | undefined; workspaceOf?: WorkspaceOf; asleepOn?: string }) {
  const s = useStaffStart(project, fleet, hostedIn, asleepOn);
  return (
    <Surface kind="card" data-ov-staff-move={asleepOn ?? ""} data-ov-staff-lead={asleepOn ? "asleep" : "none"}>
      {asleepOn ? (
        <p class="dim">Nothing hears what you write here while it's asleep. Run it on another machine and it moves there; the one on {shortHost(asleepOn)} stands down.</p>
      ) : (
        <p class="dim">No chief of staff leads this room, so nothing hears what you write here. Start one on a machine of yours.</p>
      )}
      {s.can.length > 0 && <StaffGo s={s} go={asleepOn ? "Run it on another machine" : "Start"} />}
      <StaffCannot s={s} workspaceOf={workspaceOf} />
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
