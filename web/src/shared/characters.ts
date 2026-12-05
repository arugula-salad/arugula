// A project's member characters (Arugula #1908, aru-145), as control lists
// them (`GET /api/projects/{project}/characters`): what a session's label,
// the chief of staff's tab and the fleet's rows read, so none of them
// parses a session's name. Until a project's list is here, or from a
// control without the route, a session reads by its legacy name
// (./chief-of-staff.ts). Run with `node --experimental-strip-types`.

import { CHARACTERS, type ProjectCharacter } from "./proto.gen.ts";

/** A template's word, as `CHARACTERS` keys them. */
export type Template = keyof typeof CHARACTERS;

/** The chief of staff's template. */
export const COS: Template = "cos";

const bySession = new Map<string, ProjectCharacter>();
const byProject = new Map<string, ProjectCharacter[]>();
const asked = new Map<string, Promise<void>>();
const listeners = new Set<() => void>();

/** Keep `project`'s list: what it says replaces what was known of it. */
export function learnCharacters(project: string, rows: ProjectCharacter[]): void {
  for (const r of byProject.get(project) ?? []) if (bySession.get(r.session) === r) bySession.delete(r.session);
  byProject.set(project, rows);
  for (const r of rows) bySession.set(r.session, r);
  for (const f of listeners) f();
}

/** The character a session's name is, from a list the page has, else null. */
export function characterOf(session: string | null | undefined): ProjectCharacter | null {
  return (session && bySession.get(session)) || null;
}

/** `project`'s member characters, as far as the page has them. */
export function charactersOf(project: string): readonly ProjectCharacter[] {
  return byProject.get(project) ?? [];
}

/** A template's title ("Chief of staff"), else its word. */
export function characterTitle(template: string): string {
  return (CHARACTERS as Record<string, { title: string }>)[template]?.title ?? template;
}

/** The templates of the reader's tabs on `project`'s panel, the chief of
 * staff's first and always (Start is on it before there's a row), then
 * those of the reader's own characters there that `shows` has a view for. */
export function characterTabs(project: string, shows: (template: string) => boolean = (t) => t === COS): string[] {
  const mine = charactersOf(project).filter((r) => r.mine && r.template !== COS && shows(r.template)).map((r) => r.template);
  return [COS, ...new Set(mine)];
}

/** Ask once for `project`'s list with `get` (control's `call`). A control
 * without the route answers 404: an empty list, so names read as before. */
export function loadCharacters(project: string, get: (path: string) => Promise<{ characters: ProjectCharacter[] }>): Promise<void> {
  const was = asked.get(project);
  if (was) return was;
  const p = get(`/api/projects/${encodeURIComponent(project)}/characters`).then(
    (r) => learnCharacters(project, r.characters),
    (e: { status?: number }) => {
      if (e?.status === 404) learnCharacters(project, []);
      else asked.delete(project);
    },
  );
  asked.set(project, p);
  return p;
}

export function subscribeCharacters(f: () => void): () => void {
  listeners.add(f);
  return () => void listeners.delete(f);
}
