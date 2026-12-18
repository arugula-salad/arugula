// Where you were, per project (Arugula #989, decisions 4 and 5): kept in
// your account's prefs (shared/seen.ts: `/api/me/prefs` on the hub, else
// this browser's), so the phone and the computer agree.
//
// - `app.project`: the project you were last in.
// - `app.place.<project>`: the page you were last at in it.
// - `app.pane.<project>`: the machine and pane you last had open in it.
// - `app.places.at`: when they were last saved, from any device.
//
// Opening the app opens the last project's Overview (#1617); the switcher opens
// a project at its place; Build's list of panes marks your last one (#1083). Chat,
// Settings (any scope's: it's the rail's own place, Arugula #1104) and the
// design reference are no project's place.

import { pref, setPrefs } from "../shared/seen.ts";
import { idOf, type Route } from "./paths.ts";

export const PROJECT_KEY = "app.project";
export const placeKey = (project: string) => `app.place.${project}`;
export const paneKey = (project: string) => `app.pane.${project}`;
export const SAVED_AT_KEY = "app.places.at";
/** What this browser saved as a page went away (Arugula #2376). */
export const LEFT_KEY = "arugula.places-left";

/** The pages that are no project's place to come back to. */
const NOT_A_PLACE = new Set<Route["page"]>(["home", "find", "missing", "chat", "dm", "settings", "design", "inbox", "all-boards", "installed", "deploy", "team"]);

/** The project `r` is a place of, or null when it's none to come back to. */
export function placeIn(r: Route): string | null {
  if (NOT_A_PLACE.has(r.page) || !("project" in r) || !r.project) return null;
  return r.project;
}

/** A kept path, if it's still a page of `project`'s: one of this origin's
 * paths (never `//host`), under `/p/<project>`. */
export function keptPath(v: unknown, project: string): string | null {
  if (typeof v !== "string" || !v.startsWith("/p/") || v.startsWith("//") || v.length > 400) return null;
  const segment = v.slice(3).split(/[/?#]/)[0];
  return idOf(segment) === project ? v : null;
}

/** The history state of a step to a kept place: what it names (a pane) may
 * have moved to another project since, so the machine page lets it go
 * unrestored there instead of following it (Arugula #1606). */
export const KEPT_STATE = { kept: true } as const;
export const isKeptStep = () => (history.state as { kept?: boolean } | null)?.kept === true;

/** Writes wait this long, so a run of steps is one save. */
export const SETTLE_MS = 5000;
const pending = new Map<string, string>();
let timer: ReturnType<typeof setTimeout> | undefined;
/** What the last page here saved as it went away, while that's newer than
 * the account's last save: the next page may hear the hub before that
 * save lands there (Arugula #2376). A later save, from here or another
 * device, wins. */
function left(): Record<string, unknown> {
  try {
    const v = JSON.parse(localStorage.getItem(LEFT_KEY) ?? "null") as { at?: unknown; changes?: unknown } | null;
    if (typeof v?.at !== "number" || !v.changes || typeof v.changes !== "object") return {};
    const saved = pref(SAVED_AT_KEY);
    return typeof saved === "number" && saved >= v.at ? {} : (v.changes as Record<string, unknown>);
  } catch {
    return {};
  }
}
/** A pref as it is now: what waits to be saved, else what the last page
 * here left, else what's saved. */
const now = (k: string) => pending.get(k) ?? left()[k] ?? pref(k);

/** Where you were in `project`. */
export const placeOf = (project: string) => keptPath(now(placeKey(project)), project);
/** The pane you last had open in `project`, as its machine page's path. */
export const paneOf = (project: string) => keptPath(now(paneKey(project)), project);
/** The project you were last in. */
export function lastProject(): string | null {
  const v = now(PROJECT_KEY);
  return typeof v === "string" && idOf(v) === v ? v : null;
}

/** Save what waits now. `leaving`: the page is going away, so the save
 * must outlive it, or the next page reopens the project before (Arugula
 * #2376). */
export function savePlaces(leaving = false) {
  clearTimeout(timer);
  timer = undefined;
  const changes: Record<string, unknown> = Object.fromEntries([...pending].filter(([k, v]) => pref(k) !== v));
  pending.clear();
  if (!Object.keys(changes).length) return;
  const at = Date.now();
  changes[SAVED_AT_KEY] = at;
  if (leaving) {
    try {
      localStorage.setItem(LEFT_KEY, JSON.stringify({ at, changes }));
    } catch {
      // without storage, the hub's save is all there is
    }
  }
  setPrefs(changes, leaving);
}

function keep(k: string, v: string) {
  pending.set(k, v);
  timer ??= setTimeout(() => savePlaces(), SETTLE_MS);
}

/** You're at `path` (route `r`): keep it as your place in its project. */
export function notePlace(r: Route, path: string) {
  const project = placeIn(r);
  if (!project || !keptPath(path, project)) return;
  keep(PROJECT_KEY, project);
  keep(placeKey(project), path);
}

/** A machine's page shows a pane (`path`) in `project`. */
export function notePane(project: string, path: string) {
  if (!keptPath(path, project)) return;
  keep(paneKey(project), path);
}

// Leaving the page saves what's waiting.
if (typeof addEventListener === "function") addEventListener("pagehide", () => savePlaces(true));
