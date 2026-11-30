// Running (design lift §3.9, Lift 6a, Arugula #1483): one drawer over any
// place, what runs across your machines, from the fleet the page already
// reaches, plus the project's CI runs. Alerts sit at the top ("main has
// been red for 3 hours"); then each machine as Machines draws it, its card
// with its sessions, stacked (Arugula #1626); then the CI runs; then a way
// to Machines. Each row opens what it is, and the drawer shuts behind it.
// Opened from the top bar's "N running" and the Overview's Running footer
// (`openRunning`); it has no key by default (#1534: `g r` and `p` are
// unbound). On a phone it's a sheet along the bottom, with a ×, opened from
// its address (`?running`, the Overview's Running line), Arugula #1620.

import { useEffect, useState } from "preact/hooks";
import type { CiAlerts, RunView } from "../shared/proto";
import { redLine } from "../shared/boards/text";
import { Row } from "../shared/kit/row";
import { Sheet } from "../shared/kit/sheet";
import { StateMark } from "../shared/kit/state-mark";
import { platformFetch } from "../shared/maintenance";
import { agentRunning } from "../shared/needs-you";
import { onOpenRunning, type RunningProps } from "../shared/platform-api";
import { usePhone, useSubscribe } from "../shared/ui/hooks";
import { CloseIcon, IconButton } from "../shared/ui/icons";
import { ago } from "../shared/time";
import type { Fleet, FleetPane } from "../shell/fleet";
import { kindOf } from "../shell/fleet-model";
import { names } from "../platform/links";
import { follow, pathOf } from "../platform/router";
import { runs } from "../platform/runs";
import { boot } from "./machine-page";
import { MachineCards } from "./machines-list";
import "./overview.css";
import type { AppSession } from "./session";

/** Live: an agent that runs, or any other pane its machine still has. */
const live = (p: FleetPane) => !p.stale && p.info.reason?.kind !== "exited" && (kindOf(p) !== "agent" || agentRunning(p.info));

/** The drawer's opener and the drawer (`RunningProps`). */
export function RunningPlace({ project, opened, closed, bare, session }: RunningProps & { session: AppSession | null }) {
  const [fleet, setFleet] = useState<Fleet | null>(null);
  const [open, setOpen] = useState(!!opened);
  useEffect(() => void (opened && setOpen(true)), [opened]);
  useEffect(() => onOpenRunning(() => setOpen(true)), []);
  useEffect(() => {
    let on = true;
    void boot(session).then((b) => on && setFleet(b.machines.fleet));
    return () => void (on = false);
  }, []);
  useSubscribe((fn) => fleet?.subscribe(fn) ?? (() => {}));
  const panes = fleet ? fleet.panes.filter(live) : [];
  const working = panes.filter((p) => kindOf(p) === "agent").length;
  return (
    <>
      {!bare && (
        <button type="button" class="k-top-act" data-open-running={panes.length} title="Every live process across your machines" aria-haspopup="dialog" onClick={() => setOpen(true)}>
          <StateMark state={working ? "working" : "idle"} word={`${panes.length} running`} />
        </button>
      )}
      {open && fleet && <Drawer fleet={fleet} panes={panes} project={project} session={session} close={() => (setOpen(false), closed?.())} />}
    </>
  );
}

function Drawer({ fleet, panes, project, session, close }: { fleet: Fleet; panes: FleetPane[]; project: string | null; session: AppSession | null; close: () => void }) {
  const phone = usePhone();
  const [alerts, setAlerts] = useState<CiAlerts["open"]>([]);
  const [going, setGoing] = useState<RunView[]>([]);
  useEffect(() => {
    if (!project) return;
    let on = true;
    void platformFetch(`/api/projects/${encodeURIComponent(project)}/ci-alerts`, { credentials: "same-origin" })
      .then((r) => (r.ok ? (r.json() as Promise<CiAlerts>) : null))
      .then((a) => on && setAlerts(a?.on ? a.open : []))
      .catch(() => {});
    runs.list(project, { state: "running" }, 20).then(
      (l) => on && setGoing(l.runs),
      () => {},
    );
    return () => void (on = false);
  }, [project]);
  const hosts = new Set(panes.map((p) => p.host)).size;
  const machines = project ? pathOf({ page: "machines", project, at: { at: "machines" } }, names) : null;
  // A row opens what it is, on its page: the drawer shuts behind it.
  const opens = (e: MouseEvent) => (e.target as HTMLElement).closest("a[href]") && close();
  return (
    <Sheet side title="Running" onClose={close}>
      <div class="running" data-running onClick={opens}>
        <p class="m-meta" data-running-count>
          {panes.length} live · {hosts} {hosts === 1 ? "machine" : "machines"}
        </p>
        {alerts.length > 0 && (
          <section aria-label="Alerts" data-running-alerts>
            {alerts.map((a) => (
              <div key={a.issue} role="alert" data-running-alert={a.branch}>
                <Row mark="failing" label="alert" title={redLine(a)} />
              </div>
            ))}
          </section>
        )}
        {project && <MachineCards project={project} fleet={fleet} session={session} />}
        {going.length > 0 && project && (
          <section aria-label="CI runs" data-running-runs>
            <p class="m-meta">CI runs · {going.length}</p>
            {going.map((r) => {
              const to = `/p/${project}/runs/${r.id}`;
              return <Row key={r.id} mark="working" title={r.id} meta={["ci run", r.started_at ? ago(r.started_at) : ""].filter(Boolean)} href={to} onClick={(e) => follow(e, to)} data-running-row={r.id} />;
            })}
          </section>
        )}
        {panes.length === 0 && going.length === 0 && <p class="m-meta">Nothing is running.</p>}
        {machines && (
          <a class="k-button is-plain" href={machines} onClick={(e) => follow(e, machines)} data-running-machines>
            All machines
          </a>
        )}
      </div>
      {/* After the list, so focus goes to its first row; drawn at the title's end. */}
      {phone && (
        <IconButton label="Close" class="running-close" data-running-close onClick={close}>
          <CloseIcon />
        </IconButton>
      )}
    </Sheet>
  );
}
