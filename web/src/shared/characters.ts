// A project's member characters (Arugula #1908, aru-145), as control lists
// them (`GET /api/projects/{project}/characters`): what a session's label,
// the chief of staff's tab and the fleet's rows read, so none of them
// parses a session's name. Until a project's list is here, or from a
// control without the route, a session reads by its legacy name
// (./chief-of-staff.ts). Run with `node --experimental-strip-types`.

import { CHARACTERS, VOICES, type ProjectCharacter } from "./proto.gen.ts";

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

/** The voice `row` speaks with on a call (Arugula #2008): its owner's
 * pick, else its template's. */
export function voiceOf(row: Pick<ProjectCharacter, "template" | "voice">): string {
  return row.voice ?? (CHARACTERS as Record<string, { voice: string }>)[row.template]?.voice ?? "";
}

/** A voice id as people read it ("Heart · American, female"), else the id. */
export function voiceLabel(id: string): string {
  return VOICES.find((v) => v.id === id)?.label ?? id;
}

/** The choices for `row`'s voice: its template's first (`pick` null),
 * then each voice, the one it speaks with checked. A pick the list doesn't
 * have (a blend) is listed too, so it's never shown as another. */
export function voiceChoices(row: Pick<ProjectCharacter, "template" | "voice">): { label: string; pick: string | null; checked: boolean }[] {
  const own = (CHARACTERS as Record<string, { voice: string }>)[row.template]?.voice ?? "";
  const out = [{ label: `Default: ${voiceLabel(own)}`, pick: null as string | null, checked: !row.voice }];
  if (row.voice && !VOICES.some((v) => v.id === row.voice)) out.push({ label: voiceLabel(row.voice), pick: row.voice, checked: true });
  for (const v of VOICES) out.push({ label: v.label, pick: v.id, checked: row.voice === v.id });
  return out;
}

/** Keep `voice` as the pick of `project`'s character `id`, as control
 * answered it. */
export function learnVoice(project: string, id: string, voice: string | null): void {
  const rows = byProject.get(project);
  if (rows) learnCharacters(project, rows.map((r) => (r.id === id ? { ...r, voice: voice ?? undefined } : r)));
}

export function subscribeCharacters(f: () => void): () => void {
  listeners.add(f);
  return () => void listeners.delete(f);
}
