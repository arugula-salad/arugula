// Who's reading the platform page, and their projects (M150): one read of
// the platform's `GET /api/projects`, which the page asks the platform
// alone. Then chat starts as the shell starts it, for the same account. Someone without a session here is sent through the
// hub to get one (./signin, M152): one silent hop when they're signed in on
// the hub. A hop that just came back without one isn't tried again by
// itself, and the page says where to sign in.

import type { PlatformMe, PlatformProject, PlatformProjects, ProjectCreate, ProjectPatch } from "../shared/proto.gen";
import { chat } from "../shared/chat-store";
import { platformFetch, refusalOf } from "../shared/maintenance";
import { setProtoOrigin } from "../shared/ui/prototype-frame";
import { currentProject, forgetCurrentProject, onCurrentProject, rememberTeamProject } from "./current-project";
import { PERSONAL, ownerKey } from "./owners";
import { finishSignIn, signIn, triedJustNow } from "./signin";

export type { PlatformProject };

/** Where the hub says it is (`X-Arugula-Hub` on its answers here, M152). */
let hub: string | null = null;

/** The hub's page, where people sign in and where the shell is: as the
 * hub says on its answers here, else what the dev recipes say (`just
 * dev-platform`, where this page is Vite's), else this origin. Never a
 * guess from this page's host name. */
export function controlOrigin(): string {
  return hub || (import.meta.env.VITE_CONTROL_ORIGIN as string | undefined) || location.origin;
}

/** A change to the platform: its answer, or its `{error}` thrown. */
async function send<T>(method: string, path: string, body: unknown): Promise<T> {
  const r = await platformFetch(path, { method, credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  const v = (await r.json().catch(() => ({}))) as T & { error?: string; reason?: string };
  if (!r.ok) throw new Error(refusalOf(r.status, v));
  return v;
}

const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

export const session = {
  /** Who's signed in, once the platform has said. */
  me: null as PlatformMe | null,
  projects: [] as PlatformProject[],
  /** Whether the reader is on the hosted workspaces' list (M179), which
   * starting runs needs too (M214). */
  hosted: false,
  /** null while it's asking; "signed-out" for no session; else an error. */
  state: null as null | "ready" | "signed-out" | { error: string },
  subscribe(fn: () => void) {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  },
  project(id: string | null | undefined): PlatformProject | undefined {
    return id ? this.projects.find((p) => p.id === id) : undefined;
  },
  /** The reader's own project: the first of Personal's. */
  personal(): PlatformProject | undefined {
    return this.projects.find((p) => ownerKey(p) === PERSONAL);
  },
  /** Make a project (`POST /api/projects`), then read the list again. */
  async create(body: ProjectCreate): Promise<PlatformProject> {
    const made = await send<PlatformProject>("POST", "/api/projects", body);
    await this.load();
    return made;
  },
  /** Rename, archive or move one (`PATCH /api/projects/{project}`), then
   * read the list again. */
  async patch(id: string, body: ProjectPatch) {
    await send("PATCH", `/api/projects/${encodeURIComponent(id)}`, body);
    await this.load();
  },
  /** Delete an empty one (`DELETE /api/projects/{project}`, Arugula
   * #1826), then read the list again: one with anything in it is refused,
   * saying what. */
  async remove(id: string) {
    await send("DELETE", `/api/projects/${encodeURIComponent(id)}`, undefined);
    await this.load();
  },
  async load() {
    try {
      await finishSignIn();
      const r = await platformFetch("/api/projects", { credentials: "same-origin" });
      const said = r.headers.get("x-arugula-hub");
      if (said && /^https?:\/\/[^/]+$/.test(said)) hub = said;
      // Where a Doc's prototype runs (#506): control's proto origin, if it has one.
      const proto = r.headers.get("x-arugula-proto");
      setProtoOrigin(proto && /^https?:\/\/[^/]+$/.test(proto) ? proto : null);
      const v = (await r.json().catch(() => ({}))) as PlatformProjects & { error?: string; reason?: string };
      if (r.status === 401) {
        // Off through the hub, unless that's just been tried.
        if (!triedJustNow() && (await signIn(controlOrigin()))) return;
        this.state = "signed-out";
        return changed();
      }
      if (!r.ok) throw new Error(refusalOf(r.status, v));
      const first = !this.me;
      this.me = v.me;
      this.projects = v.projects;
      this.hosted = !!v.hosted;
      this.state = "ready";
      // The current project is gone, or no longer the reader's (Arugula #880).
      const cur = currentProject();
      if (cur && !v.projects.some((p) => p.id === cur)) forgetCurrentProject();
      rememberTeamProject(v.projects);
      if (first) {
        onCurrentProject(() => rememberTeamProject(this.projects));
        const roster = v.projects.flatMap((p) => p.team?.members.filter((m) => m.account === v.me.account).map((m) => m.name) ?? []);
        chat.start(v.me.account, [v.me.login, v.me.name, ...roster]);
      }
    } catch (e) {
      this.state = { error: (e as Error).message };
    }
    changed();
  },
};
