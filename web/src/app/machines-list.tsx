// The Machines page (Arugula #1346): every machine with sessions in the
// project, a section each, its sessions as cards and each card's panes as
// rows. It took the place of Build's list of panes (#1083), the grid of
// machines (#990) and, in time, a machine's "Sessions on <host>" overview.
// This computer leads, then online before offline, yours before
// teammates'; machines with nothing of the project fold into one line at
// the bottom. The sessions you pinned come first (#1261), and the pane you
// had open last stays lit. Only the project's sessions (#1164). The
// address can name a machine (`show`) and a session's card on it (`card`):
// the page scrolls there and marks it (Arugula #1349), as the shell's
// palette, its mark and its session crumb open it.

import "./machines-list.css";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { parseMachines, type MachineAt } from "../shared/machine-paths";
import { needsYou, NEEDS_YOU } from "../shared/needs-you";
import { usePlatformApi } from "../shared/platform-api";
import { NeedsYou } from "./needs-list";
import { needsCount } from "./needs";
import { EmptyState } from "../shared/ui/block-states";
import { usePhone, useSubscribe } from "../shared/ui/hooks";
import { Caret, ChevronIcon, IconButton, PinIcon } from "../shared/ui/icons";
import { PINNED, unpin } from "../shared/session-pins";
import { sessionPins } from "../shared/session-pins-store";
import { machineOfHost } from "../shell/pins";
import { menuBelow, openMenu } from "../shared/ui/menu";
import { PageHeader } from "../shared/ui/page-header";
import { Row } from "../shared/kit/row";
import { Mark, StateMark, type State } from "../shared/kit/state-mark";
import { directory } from "../shell/hosts";
import type { Fleet, FleetPane } from "../shell/fleet";
import { KIND_LABEL, kindOf, shortHost, whatItDoes } from "../shell/fleet-model";
import { lastTabOf } from "../shell/ui/shell/session-sidebar";
import { names } from "../platform/links";
import { session as platform } from "../platform/session";
import { useProjectInbox } from "../platform/inbox";
import { paneOf } from "../platform/places-kept";
import { follow, go, pathOf } from "../platform/router";
import { machineSections, newSessionSpots, pinnedCards, statsLine, type MachineSection, type SessionCard, type SessionTab } from "./machine-list";
import { inShown, onShownProject } from "../shell/project-view";
import { AddMachine, type AddWhere } from "./add-machine";
import type { AppSession } from "./session";

type Last = { machine?: string; pane: number } | null;

/** The pane you last had open in `project` (its machine's id, if the path
 * names one), from the path kept for it. */
function lastPane(project: string): Last {
  const kept = paneOf(project);
  if (!kept) return null;
  const url = new URL(kept, location.origin);
  const rest = url.pathname.split("/").slice(4);
  const at = parseMachines(rest, url.searchParams);
  if (!at || at.at === "swarm" || at.at === "panes" || at.pane === undefined) return null;
  return { machine: at.at === "machine" ? at.machine : undefined, pane: at.pane };
}

const home = () => directory.home ?? directory.names[0];

/** Whether `p`, on `m`, is that pane. A machine without an id is the page's own daemon's (the home one). */
const isLast = (last: Last, m: MachineSection, p: FleetPane) => !!last && last.pane === p.id && (m.id ? last.machine === m.id : !last.machine || m.name === home());

/** A machine's place: by its id, else (a daemon's own page) by its name;
 * a pane on the home machine as a notification's, naming none. */
function machineAt(m: Pick<MachineSection, "id" | "name">, pane?: number): MachineAt {
  if (m.id) return { at: "machine", machine: m.id, ...(pane !== undefined ? { pane } : {}) };
  return pane !== undefined ? { at: "machines", pane, ...(m.name !== home() ? { name: m.name } : {}) } : { at: "machines", name: m.name };
}

/** The pane a session opens at: the one you had open last, if it's this
 * session's; else its last tab's in this page; else its first. */
function sessionPane(m: MachineSection, s: SessionCard, last: Last): number {
  const panes = s.tabs.flatMap((t) => t.panes);
  const mine = panes.find((p) => isLast(last, m, p));
  if (mine) return mine.id;
  let base = "";
  try {
    base = directory.base(m.name);
  } catch {
    // gone from the list: no tab kept for it
  }
  const tab = s.tabs.find((t) => t.id === lastTabOf(base, s.id));
  return (tab ?? s.tabs[0]).panes[0].id;
}


type To = (at: MachineAt) => string;

/** The machines and sessions you folded (Arugula #1628), kept on this
 * browser: a machine by its id or name, a session as `machine/session`. */
const FOLDED = "arugula.machines.folded";
function useFold(key: string): [boolean, () => void] {
  const read = () => {
    try {
      return new Set<string>(JSON.parse(localStorage.getItem(FOLDED) ?? "[]"));
    } catch {
      return new Set<string>();
    }
  };
  const [folded, setFolded] = useState(() => read().has(key));
  const flip = () => {
    const all = read();
    if (folded) all.delete(key);
    else all.add(key);
    try {
      localStorage.setItem(FOLDED, JSON.stringify([...all]));
    } catch {
      /* It's only remembered while storage works. */
    }
    setFolded(!folded);
  };
  return [folded, flip];
}

/** The fold's button: what it folds, and whether it's open. */
function Fold({ name, open, flip, controls }: { name: string; open: boolean; flip: () => void; controls: string }) {
  return (
    <IconButton label={`${open ? "Fold" : "Unfold"} ${name}`} class="machines-fold" aria-expanded={open} aria-controls={controls} data-machines-fold onClick={flip}>
      <ChevronIcon open={open} />
    </IconButton>
  );
}

/** The project's machines, in the page's order: this computer is the
 * page's own daemon's; in a browser, the machine you used last leads yours. */
function sectionsOf(project: string, fleet: Fleet, session: AppSession | null, last: Last) {
  const hosted = (id: string | undefined) => (id ? session?.daemons.find((d) => d.id === id)?.hosted : undefined);
  return machineSections(fleet.list, fleet.panes, {
    shows: (p, yours) => inShown(p, yours),
    here: directory.home,
    recent: last?.machine ?? null,
    // With nothing of the project: your machines, and the project's cloud workspaces.
    keep: (h) => (h.hosted ? hosted(h.id)?.project === project : !h.owner),
  });
}

/** The project's machines as the page draws them, each its card with its
 * sessions, stacked: the Running drawer's (Arugula #1626). No pins, and
 * the machines with nothing of the project aren't listed. */
export function MachineCards({ project, fleet, session }: { project: string; fleet: Fleet; session: AppSession | null }) {
  useSubscribe((fn) => directory.subscribe(fn));
  useSubscribe((fn) => fleet.subscribe(fn));
  useSubscribe(onShownProject);
  const phone = usePhone();
  const to: To = (at) => pathOf({ page: "machines", project, at }, names);
  const last = lastPane(project);
  const { machines } = sectionsOf(project, fleet, session, last);
  return (
    <>
      {machines.map((m) => (
        <Machine key={m.name} m={m} count={m.sessions.length} to={to} last={last} phone={phone} picked={false} />
      ))}
    </>
  );
}

export function MachinesList({
  project,
  fleet,
  show,
  card,
  add,
  cloud,
  session,
}: {
  project: string;
  fleet: Fleet;
  show?: string;
  card?: number;
  /** Add a machine open (`?add`), on "In the cloud" (`?add&cloud`, Arugula #2200). */
  add: boolean;
  cloud: boolean;
  session: AppSession | null;
}) {
  useSubscribe((fn) => directory.subscribe(fn));
  useSubscribe((fn) => fleet.subscribe(fn));
  useSubscribe((fn) => session?.subscribe(fn) ?? (() => {}));
  useSubscribe((fn) => platform.subscribe(fn));
  useSubscribe(onShownProject);
  useSubscribe((fn) => sessionPins.subscribe(fn));
  const phone = usePhone();
  const { toast } = usePlatformApi();
  const to: To = (at) => pathOf({ page: "machines", project, at }, names);
  const here = (adding: false | AddWhere = false) => to({ at: "machines", ...(adding ? { add: true } : {}), ...(adding === "cloud" ? { cloud: true } : {}) });
  const p = platform.project(project);
  const name = platform.project(project)?.name ?? "this project";
  const last = lastPane(project);
  const { machines, quiet } = sectionsOf(project, fleet, session, last);
  const idOf = (m: MachineSection) => m.id ?? machineOfHost(m.name);
  if (machines.some(idOf)) sessionPins.want();
  const { pinned, machines: below } = pinnedCards(machines, sessionPins.on ? sessionPins.pins : [], idOf);
  const cards = machines.flatMap((m) => m.sessions);
  // Needs you's count, the one its list below shows (Arugula #1654, #1718).
  const asking = needsCount(useProjectInbox(project)?.items ?? [], platform.me?.account);
  // The machine the address names, by its id or its name, and its session's card.
  const named = show ? [...machines, ...quiet].find((m) => m.id === show || m.name === show || idOf(m) === show) : undefined;
  const at = named && card !== undefined && named.sessions.some((s) => s.id === card) ? card : undefined;
  const picked = (m: MachineSection) => !!named && m.name === named.name;
  const root = useRef<HTMLElement>(null);
  const scrolled = useRef<{ key: string; el: HTMLElement } | null>(null);
  // Scrolled to it once it's drawn, once for each address. Drawn again
  // elsewhere (a machine whose sessions arrive after it leaves "with no
  // sessions" for the grid, Arugula #2462), it's scrolled to and focused
  // again, but only if focus went with the old one.
  useLayoutEffect(() => {
    const key = named ? `${named.name}/${at ?? ""}` : null;
    if (!key) return;
    const el = root.current?.querySelector<HTMLElement>("[data-machines-picked]");
    if (!el) return;
    const was = scrolled.current;
    if (was?.key === key && was.el === el) return;
    scrolled.current = { key, el };
    const lost = !document.activeElement || document.activeElement === document.body;
    if (was?.key === key && !lost) return;
    el.scrollIntoView({ block: at === undefined ? "start" : "center" });
    el.querySelector<HTMLElement>("[data-machines-session-link], [data-machines-machine-link]")?.focus({ preventScroll: true });
  });
  return (
    <section class="platform-section sw-page machines-page" data-machines-list ref={root}>
      <PageHeader
        title="Machines"
        stats={
          (machines.length > 0 || quiet.length > 0) && (
            <span class="dim" data-machines-stats>
              {statsLine(machines.length + quiet.length, cards, asking)}
            </span>
          )
        }
        actions={
          <>
            {p && (
              <button class="secondary" data-machines-add onClick={() => go(here("here"))}>
                Add a machine
              </button>
            )}
            <NewSession project={project} fleet={fleet} session={session} to={to} />
          </>
        }
      />
      {add && p && <AddMachine p={p} cloud={cloud} onClose={() => go(here(), true)} />}
      {/* Needs you, the one list (Arugula #1654): what your machines' agents ask first. */}
      <NeedsYou project={project} fleet={fleet} toast={toast} here={{ label: "On your machines", has: (i) => i.subject.type === "pane" || i.subject.type === "session" }} />
      {directory.list === null ? (
        <p class="dim">Loading…</p>
      ) : !fleet.list.length ? (
        <EmptyState
          where="page"
          title="No machines yet."
          why="Add this computer, or one in the cloud with nothing to install. Its sessions and who may steer them come with it."
          action={
            p && (
              <>
                <button class="secondary" data-machines-empty-add="here" onClick={() => go(here("here"))}>
                  This computer
                </button>{" "}
                <button class="secondary" data-machines-empty-add="cloud" onClick={() => go(here("cloud"))}>
                  In the cloud: nothing to install
                </button>
              </>
            )
          }
          data-machines-empty
        />
      ) : (
        <>
          {!machines.length && <EmptyState where="page" title={`No ${name} sessions yet.`} why="Start one with New session." data-machines-empty data-project-empty />}
          <div class="machines-grid" data-machines-grid>
          {pinned.length > 0 && (
            <section class="machines-machine" data-machines-pinned aria-labelledby="machines-pinned-head">
              <header class="machines-head">
                <span class="machines-pinned-title" role="heading" aria-level={2} id="machines-pinned-head">
                  <PinIcon size="sm" /> {PINNED}
                </span>
              </header>
              <ul class="machines-sessions">
                {pinned.map(({ pin, machine: m, session: s }) => (
                  <Session
                    key={`${pin.machine}/${pin.session}`}
                    m={m}
                    s={s}
                    to={to}
                    last={last}
                    phone={phone}
                    picked={picked(m) && s.id === at}
                    pinned={() => void sessionPins.edit((pins) => unpin(pins, pin.machine, pin.session))}
                    data-machines-pinned-session={`${pin.machine}/${pin.session}`}
                  />
                ))}
              </ul>
            </section>
          )}
          {below.map((m) => (
            <Machine key={m.name} m={m} count={machines.find((x) => x.name === m.name)!.sessions.length} to={to} last={last} phone={phone} picked={picked(m)} card={picked(m) ? at : undefined} />
          ))}
          </div>
          {quiet.length > 0 && <Quiet quiet={quiet} to={to} name={name} picked={quiet.find(picked)?.name} />}
        </>
      )}
    </section>
  );
}

/** A machine's head: its name (its page), whether it's on, Cloud, this
 * computer, whose it is; `count`, its sessions in the project. */
function Head({ m, to, count }: { m: MachineSection; to: To; count?: number }) {
  const page = to(machineAt(m));
  return (
    <>
      <a class="machines-name" href={page} title={`${m.name}: its page`} data-machines-machine-link onClick={(e) => follow(e, page)}>
        {shortHost(m.name)}
      </a>
      <span data-machines-state>
        <StateMark state={m.online ? "working" : "idle"} word={m.online ? "online" : "offline"} />
      </span>
      <span class="m-meta" data-machines-here={m.here || undefined}>
        {m.cloud ? "cloud workspace" : m.here ? "this computer" : m.owner ? `${m.owner}'s` : "yours"}
      </span>
      {count !== undefined && (
        <span class="m-meta machines-count">
          {count} {count === 1 ? "session" : "sessions"}
        </span>
      )}
    </>
  );
}

/** `picked`: the machine the address names, marked unless it names one of
 * its sessions' cards (`card`), which is. */
function Machine({ m, count, to, last, phone, picked, card }: { m: MachineSection; count: number; to: To; last: Last; phone: boolean; picked: boolean; card?: number }) {
  const key = m.id ?? m.name;
  const [folded, flip] = useFold(key);
  const open = !folded || picked;
  const list = `machines-of-${key}`;
  return (
    <section class="machines-machine" data-machines-group={key} data-machines-picked={(picked && card === undefined) || undefined} data-folded={open ? undefined : ""} aria-label={shortHost(m.name)}>
      <header class="machines-head">
        {!phone && <Fold name={shortHost(m.name)} open={open} flip={flip} controls={list} />}
        <Head m={m} to={to} count={count} />
      </header>
      <ul class="machines-sessions" id={list} hidden={!open}>
        {m.sessions.map((s) => (
          <Session key={s.id} m={m} s={s} to={to} last={last} phone={phone} picked={s.id === card} />
        ))}
      </ul>
    </section>
  );
}

/** A session as a row (Lift 6a, v6's Machines): its state, its name (it
 * opens at its last tab), what it is (lead, worker, server, shell) or that
 * it asks you, and its panes' count. Under it on a computer, its tabs
 * (Arugula #1628), each opening to its panes, and a fold that's
 * remembered; on a phone, only the panes that need you and the one you had
 * open last. A pinned one says so, unpins (`pinned`), and names its
 * machine. */
function Session({ m, s, to, last, phone, picked, pinned, ...data }: { m: MachineSection; s: SessionCard; to: To; last: Last; phone: boolean; picked?: boolean; pinned?: () => void; [k: `data-${string}`]: unknown }) {
  const open = to(machineAt(m, sessionPane(m, s, last)));
  const panes = s.tabs.flatMap((t) => t.panes);
  const asks = panes.filter((p) => needsYou(p.info));
  const shown = [...asks, ...panes.filter((p) => isLast(last, m, p) && !asks.includes(p))];
  const first = panes.find((p) => kindOf(p) === "agent") ?? panes[0];
  const word = asks.length ? NEEDS_YOU : first ? KIND_LABEL[kindOf(first)] : "";
  const key = `${m.id ?? m.name}/${s.id}`;
  const [folded, flip] = useFold(key);
  const body = `machines-tabs-${key}`;
  const tabs = s.tabs.length;
  return (
    <li class="machines-session-item" data-machines-session={s.id} data-machines-picked={picked || undefined} aria-current={picked ? "true" : undefined} data-attention={s.state} {...data}>
      {!phone && <Fold name={s.name} open={!folded} flip={flip} controls={body} />}
      <Row
        kind={picked ? "selected" : asks.length ? "need" : "plain"}
        mark={MARK[s.state] ?? "idle"}
        title={s.name}
        meta={[pinned ? `on ${shortHost(m.name)}` : "", word, phone ? "" : `${tabs} ${tabs === 1 ? "tab" : "tabs"}`, `${s.panes} ${s.panes === 1 ? "pane" : "panes"}`].filter(Boolean)}
        href={open}
        onClick={(e) => follow(e, open)}
        line={{ title: `Open ${s.name} at its last tab`, "data-machines-session-link": "" } as Parameters<typeof Row>[0]["line"]}
        open={phone ? shown.length > 0 : !folded}
      >
        <ul class="panes-rows" id={body}>
          {phone
            ? shown.map((p) => <PaneLine key={p.key} p={p} to={to(machineAt(m, p.id))} last={isLast(last, m, p)} phone />)
            : s.tabs.map((t, i) => <Tab key={t.id} m={m} t={t} n={i + 1} to={to} last={last} />)}
        </ul>
      </Row>
      {pinned && (
        <IconButton label={`Unpin ${s.name}`} title="Unpin session" class="machines-unpin" data-machines-unpin onClick={pinned}>
          <PinIcon size="sm" />
        </IconButton>
      )}
    </li>
  );
}

/** A session's tab (Arugula #1628): its mark (it needs you, it works, else
 * idle), its name, its panes' count; it opens at its first pane, or the one
 * you had open last. Open, its panes under it: open to begin with while one
 * needs you or is where you were. */
function Tab({ m, t, n, to, last }: { m: MachineSection; t: SessionTab; n: number; to: To; last: Last }) {
  const asks = t.panes.some((p) => needsYou(p.info));
  const here = t.panes.find((p) => isLast(last, m, p));
  const [open, setOpen] = useState(asks || !!here);
  const name = t.name ?? `Tab ${n}`;
  const at = to(machineAt(m, (here ?? t.panes[0]).id));
  const panes = `machines-panes-${m.id ?? m.name}-${t.id}`;
  return (
    <li class="machines-tab" data-machines-tab={t.id}>
      <Fold name={name} open={open} flip={() => setOpen(!open)} controls={panes} />
      <a class="panes-row" href={at} onClick={(e) => follow(e, at)} data-machines-tab-link>
        <Mark state={asks ? "asks" : t.panes.some((p) => p.info.attention === "working") ? "working" : "idle"} />
        <span class="panes-row-what">{name}</span>
        <span class="panes-row-meta dim">
          {t.panes.length} {t.panes.length === 1 ? "pane" : "panes"}
        </span>
      </a>
      {open && (
        <ul class="panes-rows" id={panes}>
          {t.panes.map((p) => (
            <PaneLine key={p.key} p={p} to={to(machineAt(m, p.id))} last={isLast(last, m, p)} phone={false} />
          ))}
        </ul>
      )}
    </li>
  );
}

/** A session's state as its mark. */
const MARK: Record<string, State> = { needs_input: "asks", working: "working", done: "done", idle: "idle" };

/** A pane under its session: the session rows' mark, what it does, then one
 * word (it needs you, else that it's where you were) and its kind, if what
 * it does doesn't say it. */
function PaneLine({ p, to, last, phone }: { p: FleetPane; to: string; last: boolean; phone: boolean }) {
  const asks = needsYou(p.info);
  const what = whatItDoes(p);
  const kind = KIND_LABEL[kindOf(p)];
  const meta = phone ? "" : [asks ? NEEDS_YOU : last && "where you were", kind !== what && kind].filter(Boolean).join(" · ");
  return (
    <li>
      <a class={`panes-row${p.stale ? " stale" : ""}`} href={to} title={last ? "The pane you had open last" : undefined} data-panes-pane={p.id} data-panes-host={p.host} data-panes-last={last || undefined} onClick={(e) => follow(e, to)}>
        <Mark state={asks ? "asks" : (MARK[p.info.attention] ?? "idle")} />
        <span class="panes-row-what">{what}</span>
        {meta && <span class="panes-row-meta dim">{meta}</span>}
      </a>
    </li>
  );
}

/** The machines with no session in the project: one line, which opens to a
 * list, open with the one the address names (`picked`). */
function Quiet({ quiet, to, name, picked }: { quiet: MachineSection[]; to: To; name: string; picked?: string }) {
  const n = quiet.length;
  return (
    <details class="machines-quiet" open={!!picked || undefined} data-machines-quiet>
      <summary class="dim">
        {n} {n === 1 ? "machine" : "machines"} with no {name} sessions
      </summary>
      <ul class="machines-quiet-list">
        {quiet.map((m) => (
          <li key={m.name} class="machines-head" data-machines-group={m.id ?? m.name} data-machines-picked={m.name === picked || undefined}>
            <Head m={m} to={to} />
          </li>
        ))}
      </ul>
    </details>
  );
}

/** New session: on this computer, else your one machine that's on, else
 * the one you pick; its first pane opens once it's there. The project's
 * Cloud workspaces are yours here too (Arugula #2199): a paused one's page
 * opens first, which wakes it, and the session starts once it answers. */
function NewSession({ project, fleet, session, to }: { project: string; fleet: Fleet; session: AppSession | null; to: To }) {
  const hosted = (id: string | undefined) => (id ? session?.daemons.find((d) => d.id === id)?.hosted : undefined);
  const yours = newSessionSpots(fleet.list, { project, hosted }).filter((h) => fleet.clientOf(h.name));
  if (!yours.length) return null;
  const start = (name: string) => {
    const c = fleet.clientOf(name);
    const h = fleet.host(name);
    if (!c || !h) return;
    // A paused box: its page wakes it (the list's link never does, #1658),
    // and the fleet's link dials it now rather than at its slow retry.
    const page = h.state === "asleep" && h.id ? to(machineAt({ id: h.id, name })) : null;
    if (page) {
      go(page);
      c.wake();
    }
    const before = new Set(h.summary?.sessions.map((s) => s.id) ?? []);
    let asked = false;
    const ask = () => {
      if (asked || !c.connected) return;
      asked = true;
      c.intent({ op: "new_session", name: null, from_pane: null });
    };
    ask();
    const off = fleet.subscribe(() => {
      ask();
      const h = fleet.host(name);
      const st = h?.summary;
      const s = st?.sessions.find((x) => !before.has(x.id));
      const pane = s && st?.tabs.find((t) => t.id === s.tabs[0])?.layout.panes[0]?.[0];
      if (pane === undefined) return;
      off();
      clearTimeout(timer);
      // Not if they've gone elsewhere while it woke.
      if (page && location.pathname !== new URL(page, location.origin).pathname) return;
      go(to(machineAt({ id: h!.id, name }, pane)));
    });
    // A paused box takes a while: its wake, then its daemon joining.
    const timer = setTimeout(off, page ? 90_000 : 15_000);
  };
  const here = yours.find((h) => h.name === directory.home);
  const pick = (e: MouseEvent) => {
    if (here || yours.length === 1) return start((here ?? yours[0]).name);
    openMenu(
      menuBelow(e.currentTarget as HTMLElement),
      yours.map((h) => ({ label: shortHost(h.name), run: () => start(h.name) })),
      { from: e.currentTarget as HTMLElement, label: "New session on" },
    );
  };
  return (
    <button class="secondary" data-machines-new-session onClick={pick}>
      New session{!here && yours.length > 1 && <Caret />}
    </button>
  );
}
