// An Inbox pane's filter (Arugula #1648): its `ref`, as control-wire's
// `InboxFilter` reads it (crates/control-wire/src/layout.rs; keep the two
// the same). Space-separated words: a reason (`review_requested`, …),
// `project:prj_…` and `repo:OWNER/NAME`. Words of one kind are
// alternatives; different kinds all must hold. `all` is the whole Inbox: the
// empty filter, which is said as `all` (a pane's ref is never empty).

import type { InboxItem } from "./proto";

/** The reason words, with the Inbox kind each asks for (`done`: items marked done). */
export const REASONS = [
  { word: "review_requested", kind: "review_request", label: "Review requested" },
  { word: "checks_failed", kind: "checks_failed", label: "Checks failed" },
  { word: "changes_requested", kind: "changes_requested", label: "Changes requested" },
  { word: "mentioned", kind: "mention", label: "Mentioned" },
  { word: "assigned", kind: "assigned", label: "Assigned" },
  { word: "done", kind: "", label: "Done" },
] as const;

export interface InboxFilter {
  reasons: string[];
  projects: string[];
  repos: string[];
}

const name = /^[A-Za-z0-9._-]+$/;

/** The filter `ref` says. A word it doesn't know (a newer client's) is dropped, not refused: the daemon refuses at `show`. */
export function parseFilter(ref: string): InboxFilter {
  const f: InboxFilter = { reasons: [], projects: [], repos: [] };
  const add = (list: string[], w: string) => list.includes(w) || list.push(w);
  for (const w of ref.split(/\s+/).filter((w) => w && w !== ALL)) {
    if (w.startsWith("project:")) /^prj_[A-Za-z0-9]+$/.test(w.slice(8)) && add(f.projects, w.slice(8));
    else if (w.startsWith("repo:")) {
      const [o, n, ...more] = w.slice(5).split("/");
      if (o && n && !more.length && name.test(o) && name.test(n)) add(f.repos, `${o}/${n}`);
    } else if (REASONS.some((r) => r.word === w)) add(f.reasons, w);
  }
  return f;
}

/** The whole Inbox's ref. */
export const ALL = "all";

/** The ref for `f`: reasons, then projects, then repos; `all` for none. */
export const filterRef = (f: InboxFilter): string => [...f.reasons, ...f.projects.map((p) => `project:${p}`), ...f.repos.map((r) => `repo:${r}`)].join(" ") || ALL;

/** The repo an item is about, as far as the Inbox says: a PR's or issue's GitHub address. */
export function repoOf(i: InboxItem): string | null {
  return /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/(?:pull|issues)\/\d+/.exec(i.subject.url)?.[1] ?? null;
}

/** Whether `i` passes `f`. A done item shows only when `done` is asked for. */
export function matchesFilter(f: InboxFilter, i: InboxItem): boolean {
  const reason = i.done_at ? f.reasons.includes("done") : !f.reasons.length || REASONS.some((r) => r.kind && r.kind === i.kind && f.reasons.includes(r.word));
  const repo = repoOf(i);
  return reason && (!f.projects.length || (!!i.subject.project && f.projects.includes(i.subject.project))) && (!f.repos.length || (!!repo && f.repos.some((r) => r.toLowerCase() === repo.toLowerCase())));
}

/** `f` with a reason word turned on or off. */
export const toggled = (f: InboxFilter, word: string): InboxFilter => ({ ...f, reasons: f.reasons.includes(word) ? f.reasons.filter((r) => r !== word) : [...f.reasons, word] });

/** `f` in words, for an empty list: "review requested in acme/web". */
export function filterWords(f: InboxFilter): string {
  const reasons = f.reasons.map((w) => REASONS.find((r) => r.word === w)!.label.toLowerCase());
  const where = [...f.projects.map((p) => `project ${p}`), ...f.repos];
  return [reasons.join(" or "), where.length ? `in ${where.join(" or ")}` : ""].filter(Boolean).join(" ");
}
