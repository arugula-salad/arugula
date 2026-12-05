// A chief of staff's session is named by its project's id (Arugula #1457),
// "Chief of staff · prj_…": that name routes its person's staff posts to it,
// and stays put when the project is renamed or another project shares its
// name. Where a view can mix projects, people read "Chief of staff · <the
// project's name>", else "Chief of staff", never the id; a project's own
// pages say "Chief of staff" alone (shownSession, Arugula #1561). Only a
// chief of staff's: every other session shows as it's named. Display only:
// match and route by the name itself. A session the project's character
// list names (./characters.ts, Arugula #1908) reads by its row: its
// template's title and its project; the name's shape is the fallback.

import { characterOf, characterTitle, COS } from "./characters.ts";

const CHIEF = /^Chief of staff · (prj_[A-Za-z0-9]+)$/;

/** The project a chief of staff's session name is by, or null for any
 * other session's name. */
export function chiefProject(session: string | null | undefined): string | null {
  const row = characterOf(session);
  if (row) return row.template === COS ? row.project : null;
  return (session && CHIEF.exec(session)?.[1]) || null;
}

// Its name, its block's title by the project's name and their slugs
// (`chief-of-staff-prj-…`, `chief-of-staff-arugula`).
const CHIEF_SHOWN = /^(?:Chief of staff · .+|chief-of-staff(?:-.+)?)$/;

/** A session's name (or its slug, or its title) where the page is already
 * the project's (Arugula #1561): a chief of staff's is "Chief of staff",
 * any other as it is. */
export function shownSession(name: string): string {
  const row = characterOf(name);
  if (row) return characterTitle(row.template);
  return CHIEF_SHOWN.test(name) ? "Chief of staff" : name;
}

/** A session's name as people read it where projects mix: a chief of
 * staff's by its project's name, when `projectName` knows it, else "Chief
 * of staff"; any other as it is. */
export function sessionLabel(session: string, projectName?: (id: string) => string | undefined): string {
  const row = characterOf(session);
  const project = row ? row.project : chiefProject(session);
  if (!project) return session;
  const title = characterTitle(row?.template ?? COS);
  const name = projectName?.(project)?.trim();
  return name ? `${title} · ${name}` : title;
}

/** How a chief of staff stands (#1342, Arugula #1765): `working` while a
 * turn runs, `idle` on a machine that's online (a message wakes it),
 * `asleep` on one that's offline (a message waits), `none` with no lead,
 * `unknown` where nothing tells. The app reads it from its machines
 * (PlatformApi `chiefLive`). */
export type ChiefLive = "working" | "idle" | "asleep" | "none" | "unknown";

/** Its state as a kit mark and word, and what that means for a message. */
export function chiefMark(live: ChiefLive): { state?: "working" | "idle" | "stuck"; word?: string; hint?: string } {
  if (live === "working") return { state: "working" };
  if (live === "idle") return { state: "idle", hint: "wakes on its own" };
  if (live === "asleep") return { state: "stuck", word: "asleep", hint: "messages wait" };
  if (live === "none") return { state: "idle", word: "no one leads it" };
  return {};
}
