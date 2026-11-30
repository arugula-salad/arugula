// Getting around the chat page (M75): search and Activity (your mentions
// and what needs you) over control's rooms (M123). The switcher
// (Ctrl/Cmd+K) is ./rooms'.

import { EmptyLine, EmptyState } from "../ui/block-states";
import { useEffect, useRef, useState } from "preact/hooks";
import { useSubscribe } from "../ui/hooks";
import { Markup } from "../ui/markup";
import type { ChatStore } from "../chat-store";
import type { ChatHit, ChatMessage, ChatRoom } from "../proto";
import { AuthorAvatar, roomLabel, roomSigil, machineName } from "./room";
import { AuthorName } from "./agent-name";
import { usePlatformApi, type PlatformApi } from "../platform-api";
import type { ChatRoute } from "./route";
import { handled } from "./escape";
import { Bar, BarTitle, BarWhere } from "../ui/bar";
import { ChevronIcon, IconButton } from "../ui/icons";
import { SearchField } from "../ui/search-field";
import { inView, searchTeam, type ChatScope } from "./sidebar";

export function when(at: number): string {
  const d = new Date(at);
  return new Date().toDateString() === d.toDateString()
    ? d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })
    : d.toLocaleString([], { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });
}

/** A view's head: its name (the platform page sets it as a page's, UI
 * audit #157), and a line about what's in it. */
export function ViewHead({ title, sub, phone, back = "Every thread" }: { title: string; sub?: string; phone: boolean; back?: string }) {
  const { nav } = usePlatformApi();
  return (
    <Bar
      class="chat-head chat-view-head"
      lead={
        phone ? (
          <IconButton label={back} class="chat-back" onClick={() => nav.openChat()}>
            <ChevronIcon dir="left" size="md" />
          </IconButton>
        ) : undefined
      }
      title={<BarTitle class="chat-title">{title}</BarTitle>}
      where={sub ? <BarWhere>{sub}</BarWhere> : undefined}
    />
  );
}

// ---- control's chat (M123): search and Activity over its rooms

/** What a search's hits mark (UI audit #169): its words, not its in:,
 * from: and has:, each where a word starts (`mea*` as `mea`), in any case. */
export function hitMark(q: string): RegExp | undefined {
  const words = q
    .split(/\s+/)
    .filter((w) => w && !/^(in|from|has):/i.test(w))
    .map((w) => w.replace(/^["']+|["'*]+$/g, ""))
    .filter(Boolean)
    .map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return words.length ? new RegExp(`(?<![\\p{L}\\p{N}_])(?:${words.join("|")})`, "giu") : undefined;
}

/** A message found in a room, and a way there; `mark`, what to mark in it. */
function RoomHits({ store, hits, mark }: { store: ChatStore; hits: { room: string; m: ChatMessage }[]; mark?: RegExp }) {
  const api = usePlatformApi();
  return (
    <ul class="chat-hits">
      {hits.map(({ room, m }) => {
        const r = store.room(room);
        const unread = !!r && m.seq > r.read && !store.mine(m);
        return (
          <li key={`${room}/${m.seq}`}>
            <button class={unread ? "chat-hit unread" : "chat-hit"} data-chat-hit={m.seq} data-hit-room={room} onClick={() => api.nav.openRoom(room, m.seq, m.parent)}>
              <span class="chat-hit-where">
                <span>{r ? whereOf(r, api) : "a room"}</span>
                <time>{when(m.at)}</time>
              </span>
              <span class="chat-hit-body">
                <AuthorAvatar m={m} />
                <span class={m.agent ? "chat-hit-text by-agent" : "chat-hit-text"}>
                  <AuthorName m={m} />
                  {m.text ? <Markup text={m.text} mark={mark} /> : <p class="thread-text">{m.quote}</p>}
                </span>
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

export function whereOf(r: ChatRoom, api: PlatformApi): string {
  const name = `${roomSigil(r)} ${roomLabel(r, api)}`;
  return r.machine ? `${name} · ${machineName(api, r.machine, r.machine_name ?? "")}` : name;
}

/** Search over the rooms this person reads, by control (`GET
 * /api/chat/search`: words, `mea*`, `in:#ch`, `from:@login`,
 * `has:quote`); on a team's page, that team's, unless `all`. */
export function RoomSearchView({ store, q, phone, scope, all }: { store: ChatStore; q: string; phone: boolean; scope?: ChatScope; all?: boolean }) {
  const team = searchTeam(scope, all);
  const [hits, setHits] = useState<ChatHit[] | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    let live = true;
    setErr("");
    if (!q.trim()) return setHits([]);
    setHits(null);
    store.search(q, team).then(
      (r) => live && setHits(r.found),
      (e: Error) => live && (setErr(e.message), setHits([])),
    );
    return () => {
      live = false;
    };
  }, [q, team]);
  const n = hits?.length ?? 0;
  return (
    <section class="chat-thread chat-view" aria-label="Search" data-chat-search-view>
      {/* The view's name, and what was looked for under it: a name is set as
          a page's, and the words are the reader's own. */}
      <ViewHead title="Search" sub={q ? (hits === null ? `Looking for “${q}”…` : `${n >= 50 ? "50+" : n} ${n === 1 ? "message" : "messages"} for “${q}”`) : undefined} phone={phone} />
      {phone && <ChatSearch route={{ view: "search", q, all }} phone scope={scope} />}
      <div class="thread-list">
        {!q && <EmptyLine>{team ? "Type to search this team's rooms." : "Type to search every room you read."} in:#channel, from:@someone and has:quote narrow it.</EmptyLine>}
        {q && hits?.length === 0 && !err && <EmptyLine>No messages match.</EmptyLine>}
        {err && <p class="thread-error">{err}</p>}
        <RoomHits store={store} hits={(hits ?? []).map((h) => ({ room: h.room, m: h.message }))} mark={hitMark(q)} />
      </div>
    </section>
  );
}

/** How many rooms Activity reads for mentions of you. */
const ACTIVITY_ROOMS = 30;

/** What needs you in the scope's project (Arugula #1654), and messages
 * that mention you, in the scope's rooms (Arugula #883; DMs are the
 * sidebar's). */
export function RoomActivityView({ store, phone, scope }: { store: ChatStore; phone: boolean; scope?: ChatScope }) {
  const api = usePlatformApi();
  useSubscribe((fn) => api.subscribe(fn));
  useSubscribe((fn) => store.subscribe(fn));
  // Recent mentions, read or not: the newest page of the rooms that spoke
  // most recently (those with an unread mention first), not only those
  // with one unread.
  const rooms = store.rooms.filter((r) => inView(r, scope));
  const recent = [...rooms]
    .filter((r) => r.last !== 0)
    .sort((a, b) => b.mentions - a.mentions || b.last - a.last)
    .slice(0, ACTIVITY_ROOMS)
    .map((r) => r.id);
  useEffect(() => {
    for (const id of recent) void store.load(id).catch(() => {});
  }, [recent.join(",")]);
  const hits: { room: string; m: ChatMessage }[] = [];
  for (const r of rooms) for (const m of store.messages(r.id)?.list ?? []) if (m.mentions.includes(store.me) && m.deleted === null) hits.push({ room: r.id, m });
  hits.sort((a, b) => b.m.at - a.m.at);
  // Needs you, the one list (Arugula #1654), for the scope's project, where the page has it.
  const NeedsYou = scope?.project ? api.NeedsYou : undefined;
  return (
    <section class="chat-thread chat-view" aria-label="Activity" data-chat-activity-view>
      <ViewHead title="Activity" sub="What needs you, and mentions of you" phone={phone} />
      <div class="thread-list">
        {NeedsYou && <NeedsYou project={scope!.project!} />}
        {hits.length === 0 && !NeedsYou && (
          <EmptyState title="Nothing for you yet." why="When an agent asks you something or finishes, or someone @mentions you, it's here." />
        )}
        {hits.length > 0 && NeedsYou && <h3 class="activity-head">Messages</h3>}
        <RoomHits store={store} hits={hits.slice(0, 100)} />
      </div>
    </section>
  );
}

/** The bar's search field: results show as you type. On a phone (#889)
 * it heads the results instead, opened from the list's search button: it
 * takes the focus when it's empty, and emptying it stays on the results.
 * `slash`: chat is the page (not a block), so `/` finds it. */
export function ChatSearch({ route, phone, scope, slash }: { route: ChatRoute; phone?: boolean; scope?: ChatScope; slash?: boolean }) {
  const { nav } = usePlatformApi();
  const shown = route.view === "search" ? (route.q ?? "") : "";
  const [text, setText] = useState(shown);
  const timer = useRef<number | undefined>(undefined);
  const input = useRef<HTMLInputElement>(null);
  // Leaving the results (a channel picked) clears it.
  useEffect(() => {
    if (route.view !== "search") setText("");
  }, [route.view]);
  useEffect(() => () => clearTimeout(timer.current), []);
  useEffect(() => {
    if (phone && !shown) input.current?.focus();
  }, []);
  const go = (v: string, now = false) => {
    clearTimeout(timer.current);
    const run = () => (v.trim() || phone ? nav.openChatView("search", v.trim(), route.all) : route.view === "search" && nav.openChat());
    if (now) run();
    else timer.current = window.setTimeout(run, 200);
  };
  return (
    <>
      <SearchField
        class="chat-search"
        inputRef={input}
        label="Search chat"
        small={!phone}
        slash={slash}
        data-chat-search
        value={text}
        onValue={(v) => {
          setText(v);
          go(v);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") go(text, true);
          if (e.key === "Escape") {
            handled(e);
            setText("");
            go("", true);
            input.current?.blur();
          }
        }}
      />
      {/* A team's page searches its team's rooms; the URL carries the choice (#883). */}
      {scope?.team && route.view === "search" && (
        <div class="seg small chat-search-all" role="group" aria-label="Which teams' rooms" data-chat-search-all={route.all ? "all" : "team"}>
          <button type="button" aria-pressed={!route.all} onClick={() => nav.openChatView("search", text.trim(), false)}>
            This team
          </button>
          <button type="button" aria-pressed={!!route.all} title="Search every team's rooms, not only this one's" onClick={() => nav.openChatView("search", text.trim(), true)}>
            All teams
          </button>
        </div>
      )}
    </>
  );
}
