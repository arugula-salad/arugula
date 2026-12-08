// Open anything on a place (Arugula #1602): what a board's or the
// Overview's Add a pane offers, as panes its layout keeps
// (`show kind place`'s kinds). Your machines' shells and agents (and a new
// shell on one), every room you can read and the team's people (a DM,
// made when it's picked) and public channels, the project's Docs, its
// PRs, issues and runs (the project's work, searched on the server), its
// other boards, and an address typed as a web page. What the place has itself (a board's
// channel, Docs, PRs and rows) comes first.

import { useEffect, useRef, useState } from "preact/hooks";
import { boards } from "../boards/store";
import { chat } from "../chat-store";
import { dmLabel } from "../chat/members";
import { loudness } from "../chat/unread";
import { usePlatformApi } from "../platform-api";
import type { BoardWorkItem, ChatRoom, LayoutNewPane } from "../proto";
import { useSubscribe } from "../ui/hooks";
import { score, type Found, type OpenKind, type Query } from "./match";
import type { Source } from "./picker";

type F = Found<LayoutNewPane>;

const pane = (kind: LayoutNewPane["kind"], ref: string, title: string, machine: string | null = null, state: string | null = null): LayoutNewPane => ({ kind, ref, title, machine, state });

/** What the place has itself, first in its kinds. */
export type Own = Partial<Record<OpenKind, F[]>>;

/** How many of the project's newest work items the empty box reads. */
const NEWEST = 30;

const TITLES: Record<OpenKind, string> = { terminal: "Terminal", agent: "Agent", chat: "Chat", doc: "Docs", pr: "Pull requests", issue: "Issues", board: "Boards", inbox: "Inbox", web: "Web page", run: "Runs" };

/** A room as a row: a channel's `#name`, a DM's people, a thread's title. */
function roomFound(r: ChatRoom): F {
  const label = r.kind === "channel" ? `#${r.name}` : r.kind === "dm" ? `@${dmLabel(r)}` : r.name;
  return { key: r.id, kind: "chat", label, person: r.kind === "dm", word: r.kind === "dm" ? "DM" : r.kind === "object" ? "thread" : undefined, unread: loudness(r), take: pane("room", r.id, label) };
}

/** A project work item as a pane: a PR, a native issue's card, a GitHub issue, a run. Tracker items have no pane yet. */
function workFound(w: BoardWorkItem): F | null {
  const p = w.pointer;
  if (w.kind === "pr" && w.repo && w.number != null) return { key: `${w.repo}#${w.number}`, kind: "pr", label: w.title, meta: `${w.repo}#${w.number} · ${w.state}`, take: pane("pr", `${w.repo}#${w.number}`, `#${w.number} ${w.title}`) };
  if (w.kind === "issue" && p.kind === "issue") return { key: p.id, kind: "issue", label: w.title, meta: `#${w.number ?? ""} · ${w.state}`, take: pane("card", p.id, w.title) };
  if (w.kind === "issue" && w.source === "github" && w.repo && w.number != null) return { key: `${w.repo}#${w.number}`, kind: "issue", label: w.title, meta: `${w.repo}#${w.number} · ${w.state}`, take: pane("issue", `${w.repo}#${w.number}`, `#${w.number} ${w.title}`) };
  if (w.kind === "run" && p.kind === "run") return { key: p.id, kind: "run", label: w.title, meta: w.state, take: pane("run", p.id, `Run · ${w.title}`, null, w.state) };
  return null;
}

/** The sources for a place of `project`: open with the sheet, they read what they offer then. */
export function usePlaceSources(project: string, own: Own = {}, here?: string, place?: string): Source<LayoutNewPane>[] {
  const api = usePlatformApi();
  useSubscribe((fn) => chat.subscribe(fn));
  // The machine page swaps its api with the machine (Arugula #2017).
  useSubscribe((fn) => api.subscribe(fn), [api.subscribe]);
  useSubscribe((fn) => api.machinePanes?.watch(fn) ?? (() => {}), [api.machinePanes]);
  const [docs, setDocs] = useState<F[] | null>(null);
  const [work, setWork] = useState<F[] | null>(null);
  const [boardList, setBoardList] = useState<F[] | null>(null);
  useEffect(() => {
    // The project's open boards, newest first; not the one you're on.
    boards.list(project).then(
      (l) => setBoardList(l.boards.filter((b) => !b.closed_at && b.id !== here).sort((a, b) => b.updated_at - a.updated_at).map((b) => ({ key: b.id, kind: "board", label: b.title, meta: b.goal || undefined, take: pane("board", b.id, b.title) }))),
      () => setBoardList([]),
    );
    boards.docs(project).then(
      (l) => setDocs([...l.docs].sort((a, b) => b.updated_at - a.updated_at).map((d) => ({ key: d.id, kind: "doc", label: d.title, take: pane("doc", d.id, d.title) }))),
      () => setDocs([]),
    );
    boards.work(project, "", NEWEST).then(
      (l) => setWork(l.items.flatMap((w) => workFound(w) ?? [])),
      () => setWork([]),
    );
  }, [project]);
  // One search of the project's work for Issues, PRs and Runs alike.
  const searched = useRef(new Map<string, Promise<F[]>>());
  const searchWork = (kind: OpenKind) => (words: string) => {
    let p = searched.current.get(words);
    if (!p) searched.current.set(words, (p = boards.work(project, words, 20).then((l) => l.items.flatMap((w) => workFound(w) ?? []))));
    return p.then((l) => l.filter((f) => f.kind === kind));
  };

  const machines = api.machinePanes?.list() ?? [];
  const panes = machines.flatMap((m) => m.panes.map((p) => ({ ...p, m }))).sort((a, b) => b.last - a.last);
  const paneFound = (kind: OpenKind) =>
    panes
      .filter((p) => p.agent === (kind === "agent"))
      .map((p): F => ({ key: `${p.m.machine}:%${p.pane}`, kind, label: p.title || `pane ${p.pane}`, meta: `${p.m.name} · %${p.pane}`, take: pane("terminal", `%${p.pane}`, p.title || `${p.m.name} %${p.pane}`, p.m.machine) }));
  const newShell = api.machinePanes?.newShell;

  const rooms = chat.on ? chat.rooms.filter((r) => (r.kind === "channel" || r.kind === "dm" || r.kind === "object") && !r.archived).sort((a, b) => b.last - a.last) : [];
  const dmWith = new Set(rooms.flatMap((r) => (r.kind === "dm" && r.others.length === 1 ? [r.others[0]!.account] : [])));
  const people: F[] = chat.on
    ? api.teams().flatMap((t) =>
        t.roster.members
          .filter((m) => m.account !== chat.me && !dmWith.has(m.account))
          .map((m): F => ({ key: `person:${t.team}:${m.account}`, kind: "chat", label: `@${m.name}`, meta: t.roster.name, person: true, word: "person", take: () => chat.newDm(t.team, m.account).then((r) => pane("room", r.id, `@${m.name}`), () => null) })),
      )
    : [];
  // Public channels you haven't joined: the server's, joined when picked.
  const searchChannels = async (words: string): Promise<F[]> => {
    const lists = await Promise.all(api.teams().map((t) => chat.channels(t.team, words).then((cs) => cs.map((c) => ({ c, t })), () => [])));
    return lists.flat().flatMap(({ c, t }) =>
      c.joined || c.archived ? [] : [{ key: c.id, kind: "chat" as const, label: `#${c.name}`, meta: `${t.roster.name} · join`, take: () => chat.join(c.id).then((r) => pane("room", r.id, `#${c.name}`), () => null) }],
    );
  };

  const first = (kind: OpenKind, rest: F[] | null): F[] | null => {
    const mine = own[kind] ?? [];
    if (rest === null) return mine.length ? mine : null;
    const keys = new Set(mine.map((f) => f.key));
    return [...mine, ...rest.filter((f) => !keys.has(f.key))];
  };
  const of = (kind: OpenKind) => (work === null ? null : work.filter((f) => f.kind === kind));

  const sources: Source<LayoutNewPane>[] = [];
  if (api.machinePanes) {
    sources.push({
      kind: "terminal",
      title: TITLES.terminal,
      known: paneFound("terminal"),
      fresh: (q) =>
        newShell && q.only === null
          ? machines
              .map((m): F => ({ key: `new:${m.machine}`, kind: "terminal", label: `New shell on ${m.name}`, take: () => newShell(m.machine, place).then((n) => pane("terminal", `%${n}`, `${m.name} shell`, m.machine), (e: unknown) => { throw new Error(`Couldn't start a shell on ${m.name}: ${e instanceof Error ? e.message : String(e)}`); }) }))
              .filter((f) => !q.words || score(f, q.words) !== null)
              .slice(0, 3)
          : [],
    });
    sources.push({ kind: "agent", title: TITLES.agent, known: paneFound("agent") });
  }
  if (chat.on) sources.push({ kind: "chat", title: TITLES.chat, known: first("chat", [...rooms.map(roomFound), ...people]), search: searchChannels });
  sources.push({ kind: "doc", title: TITLES.doc, known: first("doc", docs) });
  sources.push({ kind: "pr", title: TITLES.pr, known: first("pr", of("pr")), search: searchWork("pr") });
  sources.push({ kind: "issue", title: TITLES.issue, known: first("issue", of("issue")), search: searchWork("issue") });
  sources.push({ kind: "board", title: TITLES.board, known: first("board", boardList) });
  // One entry: an unfiltered Inbox, filtered from the pane (#1648).
  sources.push({ kind: "inbox", title: TITLES.inbox, known: first("inbox", [{ key: "inbox", kind: "inbox", label: "Inbox", meta: "everything waiting on you", take: pane("inbox", "all", "Inbox") }]) });
  sources.push({ kind: "web", title: TITLES.web, known: [], fresh: (q) => webFound(q, machines) });
  sources.push({ kind: "run", title: TITLES.run, known: first("run", of("run")), search: searchWork("run") });
  return sources;
}

/** An address typed: the page, or a port on each of your machines. */
function webFound(q: Query, machines: { machine: string; name: string }[]): F[] {
  if (q.only !== "web") return [];
  const port = /^(?:localhost)?:(\d{1,5})(\/\S*)?$/i.exec(q.words);
  if (port)
    return machines.slice(0, 3).map((m) => ({ key: `port:${m.machine}:${port[1]}`, kind: "web", label: `Port ${port[1]} on ${m.name}`, take: pane("preview", `${port[1]}${port[2] ?? ""}`, `${m.name}:${port[1]}`, m.machine) }));
  const url = /^https?:\/\//i.test(q.words) ? q.words : `https://${q.words}`;
  let host = url;
  try {
    host = new URL(url).host;
  } catch {
    return [];
  }
  return [{ key: url, kind: "web", label: `Open ${url}`, take: pane("preview", url, host) }];
}
