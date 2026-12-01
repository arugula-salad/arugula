// Open anything (Arugula #1602): what the box's words mean and which of
// each kind's things they match, best first. Pure, for the picker
// (./picker.tsx) and its test (scripts/open-anything.test.mjs).

/** The kinds, in the order the picker lists them. */
export const KINDS = ["terminal", "agent", "chat", "doc", "pr", "issue", "board", "inbox", "web", "run"] as const;
export type OpenKind = (typeof KINDS)[number];

import type { Loudness } from "../chat/unread";

/** One thing the picker offers; `take` is what picking it gives (made then, for a DM or a new shell); one that throws says why in the picker. */
export interface Found<T> {
  /** Unique in its kind. */
  key: string;
  kind: OpenKind;
  label: string;
  meta?: string;
  /** The kind word on its row, when not its kind's ("DM", "person"). */
  word?: string;
  /** Why it can't be picked here, said in its row. */
  refused?: string;
  /** Its row's own `data-` attributes, for a page's specs. */
  data?: Record<`data-${string}`, string>;
  /** A room's unread (#1623), as Chat's rows: bold, else dim; its count, `@` when it mentions you. */
  unread?: Loudness;
  /** A person or a DM: what `@` narrows to. */
  person?: boolean;
  take: T | (() => Promise<T | null>);
}

/** What's typed: its words, and the kind a leading `#`, `@` or an address narrows to. */
export interface Query {
  words: string;
  only: "chat" | "people" | "web" | null;
}

/** An address: `https://…`, `example.com/…`, `localhost:3000` or a port (`:3000`). */
export const isAddress = (s: string) => /^(https?:\/\/\S+|(localhost|[\w-]+(\.[\w-]+)+)(:\d{1,5})?(\/\S*)?|:\d{1,5}(\/\S*)?)$/i.test(s);

export function parse(typed: string): Query {
  const t = typed.trim();
  if (t.startsWith("#")) return { words: t.slice(1).trim(), only: "chat" };
  if (t.startsWith("@")) return { words: t.slice(1).trim(), only: "people" };
  if (isAddress(t)) return { words: t, only: "web" };
  return { words: t, only: null };
}

/** How well `f` matches `words`, lower first; null: it doesn't. Every word must match its label or meta. */
export function score(f: { label: string; meta?: string }, words: string): number | null {
  const ws = words.toLowerCase().split(/\s+/).filter(Boolean);
  if (!ws.length) return 0;
  const label = f.label.toLowerCase().replace(/^[#@]/, "");
  const meta = (f.meta ?? "").toLowerCase();
  let total = 0;
  for (const w of ws) {
    const s = label.startsWith(w) ? 0 : new RegExp(`(^|[^a-z0-9])${w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`).test(label) ? 1 : label.includes(w) ? 2 : meta.includes(w) ? 3 : null;
    if (s === null) return null;
    total += s;
  }
  return total;
}

/** Most matches a kind lists while typing. */
export const MOST = 8;

/** Whether a kind is offered for `q`. */
export function offers(kind: OpenKind, q: Query): boolean {
  if (q.only === "chat" || q.only === "people") return kind === "chat";
  if (q.only === "web") return kind === "web";
  return true;
}

/**
 * One kind's rows for `q`: its "new …" lines, then with no words up to
 * `recent` of its things (newest first, as given), else those that match,
 * best first (ties keep their order). `found` is what a search answered
 * for these words, after what's known here, without the same thing twice.
 */
export function rowsOf<T>(q: Query, fresh: Found<T>[], known: Found<T>[], found: Found<T>[] = [], recent = 3): Found<T>[] {
  if (!q.words) return [...fresh, ...known.filter((f) => !f.person).slice(0, recent)];
  const seen = new Set<string>();
  const pool = [...known, ...found].filter((f) => !seen.has(f.key) && (seen.add(f.key), true)).filter((f) => q.only !== "people" || f.person);
  // A search's answer may match on more than its title: it stays, after the titles that match.
  const searched = new Set(found.map((f) => f.key));
  const scored = pool.flatMap((f, i) => {
    const s = score(f, q.words) ?? (searched.has(f.key) ? 9 : null);
    return s === null ? [] : [{ f, s, i }];
  });
  scored.sort((a, b) => a.s - b.s || a.i - b.i);
  return [...fresh, ...scored.slice(0, MOST).map((x) => x.f)];
}
