// Open anything (Arugula #1602): one box for whatever a pane can show. Empty,
// it lists up to 3 recent things of each kind, after the kind's "new …"
// line; typed, it matches every kind at once (what's here as you type, the
// server's search a moment after), grouped by kind, best first. `#` narrows
// to chat, `@` to people and DMs, an address to a web page. Enter opens the
// top one, the arrows move, Escape is the sheet's. Its sources say what
// each kind offers and what picking one gives, so Add a pane, Machines'
// + and ⌘K (#1578) can each put it where they need it.

import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { Row } from "../kit/row";
import { Count } from "../ui/state-chip";
import "./open-anything.css";
import { KINDS, offers, parse, rowsOf, type Found, type OpenKind, type Query } from "./match";

export type { Found, OpenKind, Query };

/** What one kind offers. */
export interface Source<T> {
  kind: OpenKind;
  title: string;
  /** Its things known here, newest first; null while they're read. */
  known: Found<T>[] | null;
  /** Its "new …" lines for what's typed (a new shell, the address typed). */
  fresh?: (q: Query) => Found<T>[];
  /** The server's search for these words. */
  search?: (words: string) => Promise<Found<T>[]>;
}

/** How long typing pauses before the server is asked. */
const PAUSE = 250;

export function OpenAnything<T>({
  sources,
  pick,
  chosen,
  label = "What to open",
  children,
}: {
  sources: Source<T>[];
  pick: (t: T) => void | Promise<void>;
  /** The row picked last, when picking one chooses rather than opens (Machines' kinds): marked until something is typed. */
  chosen?: string;
  label?: string;
  children?: ComponentChildren;
}) {
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  // Why the last pick didn't open (a new shell its machine refused).
  const [failed, setFailed] = useState("");
  const [found, setFound] = useState<{ words: string; by: Partial<Record<OpenKind, Found<T>[]>>; waiting: Set<OpenKind> }>({ words: "", by: {}, waiting: new Set() });
  const box = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const q = parse(typed);
  const searchers = sources.filter((s) => s.search && offers(s.kind, q));

  useEffect(() => {
    const words = q.words;
    if (words.length < 2 || !searchers.length) return setFound({ words, by: {}, waiting: new Set() });
    setFound({ words, by: {}, waiting: new Set(searchers.map((s) => s.kind)) });
    let live = true;
    const timer = window.setTimeout(() => {
      for (const s of searchers)
        s.search!(words).then(
          (items) => live && setFound((f) => (f.words === words ? { words, by: { ...f.by, [s.kind]: items }, waiting: without(f.waiting, s.kind) } : f)),
          () => live && setFound((f) => (f.words === words ? { ...f, waiting: without(f.waiting, s.kind) } : f)),
        );
    }, PAUSE);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [q.words, q.only]);

  const groups = KINDS.flatMap((kind) => {
    const s = sources.find((x) => x.kind === kind);
    if (!s || !offers(kind, q)) return [];
    const fresh = s.fresh?.(q) ?? [];
    const rows = rowsOf(q, fresh, s.known ?? [], found.words === q.words ? found.by[kind] : undefined);
    const reading = s.known === null || found.waiting.has(kind);
    return rows.length || reading ? [{ s, rows, fresh: new Set(fresh), reading }] : [];
  });
  const top = groups.flatMap((g) => g.rows).find((f) => f.refused === undefined);
  const marked = (f: Found<T>) => (chosen !== undefined && !typed.trim() ? f.key === chosen : f === top);

  const choose = async (f: Found<T>) => {
    if (busy) return;
    setBusy(true);
    setFailed("");
    try {
      const t = typeof f.take === "function" ? await (f.take as () => Promise<T | null>)() : f.take;
      if (t !== null) await pick(t);
    } catch (e) {
      setFailed(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  const lines = () => [...(list.current?.querySelectorAll<HTMLElement>(".k-row-line") ?? [])];
  const move = (e: KeyboardEvent) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    // The box and the rows; a control between them (where it goes) keeps its own arrows.
    if (e.target !== box.current && !list.current?.contains(e.target as Node)) return;
    const all = lines();
    const at = all.indexOf(document.activeElement as HTMLElement);
    const next = e.key === "ArrowDown" ? at + 1 : at - 1;
    e.preventDefault();
    if (next < 0) box.current?.focus();
    else all[Math.min(next, all.length - 1)]?.focus();
  };

  return (
    <div class="open-anything" data-open-anything onKeyDown={move}>
      <input
        ref={box}
        type="search"
        value={typed}
        placeholder="Open anything: a name, #room, @person or an address"
        aria-label={label}
        autoFocus
        autocomplete="off"
        data-open-anything-box
        onInput={(e) => setTyped(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && top) {
            e.preventDefault();
            void choose(top);
          }
        }}
      />
      {children}
      {failed && (
        <p class="control-error" role="alert" data-open-anything-failed>
          {failed}
        </p>
      )}
      <div ref={list} class="open-anything-list" inert={busy}>
        {groups.map(({ s, rows, fresh, reading }) => (
          <section key={s.kind} class="open-anything-group" data-open-anything-kind={s.kind}>
            <h3 class="m-meta">{s.title}</h3>
            {rows.map((f) => (
              <Row key={f.key} {...f.data} kind={marked(f) ? "selected" : "plain"} inert={f.refused !== undefined} label={fresh.has(f) ? undefined : (f.word ?? WORD[f.kind])} title={f.label} bold={f.unread?.bold} data-read={f.unread?.read ? "" : undefined} meta={metaOf(f)} onClick={() => void choose(f)} data-open-anything-row={f.key} />
            ))}
            {reading && !rows.length && <p class="m-meta">{s.known === null ? "Reading…" : "Searching…"}</p>}
          </section>
        ))}
        {!groups.length && <p class="m-meta" data-open-anything-none>{typed.trim() ? `Nothing matches “${typed.trim()}”.` : "Nothing to open here yet."}</p>}
      </div>
    </div>
  );
}

const without = <K,>(s: Set<K>, k: K) => new Set([...s].filter((x) => x !== k));

/** The kind word on a row, unless it says its own. */
const WORD: Record<OpenKind, string> = { terminal: "shell", agent: "agent", chat: "room", doc: "doc", pr: "PR", issue: "issue", board: "board", inbox: "Inbox", web: "page", run: "run" };

/** A row's meta: why it's refused, else its words and a room's unread count. */
function metaOf<T>(f: Found<T>): ComponentChildren[] | undefined {
  if (f.refused) return [f.refused];
  const u = f.unread;
  const m = [f.meta, u && u.n > 0 && <Count for={u.mention ? "mention" : "you"}>{u.mention ? `@${u.n}` : u.n}</Count>].filter(Boolean);
  return m.length ? m : undefined;
}
