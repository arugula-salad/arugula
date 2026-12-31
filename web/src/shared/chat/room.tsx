// A room of control's chat (M123): its messages, the box to write in, and
// a message's pane chip. The chat page shows it (./chat-rooms), and so does
// the drawer beside a pane when its thread is opened from the pane. The
// room is control's, so it reads and posts with every machine asleep; only
// a pane's chip, when it opens, needs its machine. What it knows of
// machines and panes comes from the page (../platform-api): the shell's
// fleet, or nothing on the platform page.
//
// A quote is the lines someone chose from a pane, copied into the message
// (S41 decision 1): the page reads the pane end to end and the person
// trims it. Whether a chip opens is control's to say (`pane.opens`: the
// reader may reach that machine); one that doesn't is inert, and the quote
// is all they see.

import { isAgentRoom, isAgentsRoom, isBoardChannel, roomTags, tagProjects } from "./agent-rooms";
import { boardTitle, useLedBoards, useProjectsBoards } from "./project-boards";
import { roleAt, TAG_RULE, tagAt, tagOptions, tagsIn, type RoomTags, type TaggedMessage } from "./tags";
import { createContext, Fragment, type ComponentChildren } from "preact";
import { useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { chat, type PaneQuote } from "../chat-store";
import type { ChatMessage, ChatRoom, ChatThreadAgent, ChatToGithub } from "../proto";
import { AgentsChip } from "./agents-chip";
import { authorLabel, ciName, cosMentions, githubLogin, isArugulaLine, isLogLine, isSystemLine, lineApart, lineParts, machineHandle, machineMentions, sessionSlug, webhookName } from "./agents";
import { targets, ToRow, wakes } from "./thread-agents";
import { ChatMarkdown } from "./chat-markdown";
import { mentionToken } from "../ui/markup";
import { MsgAvatar } from "./avatar";
import { AuthorName, TwinOwners } from "./agent-name";
import { agentFace, chatAgentName, twinOwners } from "../agent-name";
import { TypingLine } from "./typing";
import { asksArugula, warmsIn } from "./warm";
import { BROADCAST_CONFIRM_OVER, broadcastOptions, usesBroadcast } from "./alerts";
// Saved items (#116) fill the toolbar's save, mark-unread and reminder hooks.
import "./saved-hooks";
import { EmojiPicker } from "./emoji-picker";
import { MessagePreviews, unsaid, useChips, useLinked } from "./previews";
import { useBackCloses } from "../ui/back-closes";
import { closeMenu, MenuHost, pressedShut, type MenuItem } from "../ui/menu";
import { hookFor, itemsOf, openMsgMenu } from "./msg-actions";
import { QUICK } from "./reactions";
import { AttachButton, attachKey, AttachChips, dropTarget, filesOf, MessageFiles, useAttachments } from "./files-ui";
import { PinnedMark, SystemLine } from "./pins-ui";
// Pins (#119) fill the ⋯ menu's pin hook.
import "./pins-hooks";
import { MentionStatus } from "./mention-status";
import { mayReact, ReactionChips, ReactMenu, ReactPicker, ReactRow, useLongPress } from "./reactions-ui";
import { findEmoji, rememberEmoji, useEmoji } from "./emoji";
import { useSubscribe } from "../ui/hooks";
import { useChatShown } from "./shown";
import { usePlatformApi, type PlatformApi } from "../platform-api";
import { ReplyTag, setThreadNav, ThreadFooter } from "./thread-ui";
import { AskMessage, askOfMessage } from "./ask-card";
import { CallSummaryBody } from "./call-summary";
import { CallItemMessage } from "./call-item";
import { answerVia, SaidAvatar, SaidHead, saidOf, SessionCardMessage, sessionOf } from "./session-card";
import { dmLabel } from "./members";
import { SignIn } from "./sign-in";
import { handled } from "./escape";
import { savedAnchor, useAnchor } from "./use-anchor";
import { ArrowIcon, BookmarkIcon, CloseIcon, IconButton, MachineIcon, Mark, MoreIcon, QuotePaneIcon, ReactIcon, SendIcon, ThreadIcon } from "../ui/icons";
import { presence } from "./presence";
import { BlockLoading, EmptyState } from "../ui/block-states";
import { Time } from "../ui/time";
import { Chip } from "../ui/state-chip";
import { useArrivals } from "../kit/news";

// ---- machines, by control's id for them

/** A machine's name here, from control's id for it. */
export function machineName(api: PlatformApi, id: string | null | undefined, fallback = ""): string {
  if (!id) return fallback;
  return api.machine(id)?.name ?? fallback;
}

/** Whether a machine answers now. */
export function machineUp(api: PlatformApi, id: string | null | undefined): boolean {
  return !!api.machine(id)?.up;
}

/** What a room is called: `#name`, the other person, or the pane's title. */
export function roomLabel(r: ChatRoom, api: PlatformApi): string {
  if (r.kind === "channel") return r.name;
  if (r.kind === "dm") return dmLabel(r);
  if (r.kind === "pane" && r.target !== null) {
    const what = api.paneTitle(r.machine, r.target);
    // While its machine sleeps the fleet may not know it: the last title
    // this browser saw.
    return `%${r.target}${titled(r.id, what) ? ` ${titled(r.id, what)}` : ""}`;
  }
  if (r.kind === "session" && r.target !== null) {
    return titled(r.id, api.sessionName(r.machine, r.target)) || r.name;
  }
  return r.name;
}

const TITLES_KEY = "chat.roomTitles";
let titles: Record<string, string> | null = null;

/** A pane's or session's title for its room: `now` when known (kept), else
 * the last one kept in this browser. */
function titled(room: string, now: string): string {
  if (!titles) {
    try {
      titles = JSON.parse(localStorage.getItem(TITLES_KEY) ?? "{}") as Record<string, string>;
    } catch {
      titles = {};
    }
  }
  if (!now) return titles[room] ?? "";
  if (titles[room] !== now) {
    titles[room] = now;
    try {
      localStorage.setItem(TITLES_KEY, JSON.stringify(titles));
    } catch {
      // kept for this page only
    }
  }
  return now;
}

/** A room's mark: # a channel, @ a DM, ↳ a pane, ▤ a session, ◇ an
 * object's thread (M196), ⌂ an archive; # #agents and a board's channel
 * (Arugula #1522), which are channels to the people in them. */
export function roomSigil(r: ChatRoom): string {
  // The chief of staff's room: its ✦, wherever it shows (#1617).
  if (r.staff) return "✦";
  if (isAgentRoom(r)) return "#";
  if (r.kind === "object") return "◇";
  return r.kind === "channel" ? "#" : r.kind === "dm" ? "@" : r.kind === "pane" ? "↳" : r.kind === "session" ? "▤" : "⌂";
}

// ---- agents (M197)

/** The chief of staff's face in `@`'s rows (../agent-name.ts `agentFace`). */
const COS_FACE = { glyph: "✦" };

/** A message's picture: its author's, or its agent's machine's (M197); a
 * lead's or the chief of staff's by its role (Arugula #1715). In `room`,
 * an agent's dot says what it's doing (Arugula #2185). */
export function AuthorAvatar({ m, room }: { m: ChatMessage; room?: string }) {
  const led = useLedBoards();
  // Arugula's own message (#2049): its mark on its own tile, not a person's
  // letters; with no `--id` the circle has no tint.
  if (isArugulaLine(m))
    return (
      <span class="msg-avatar" aria-hidden="true" data-arugula-avatar>
        <Mark />
      </span>
    );
  const gh = githubLogin(m);
  if (gh) return <MsgAvatar who={`github:${gh}`} name={gh} dot />;
  const ci = ciName(m);
  if (ci) return <MsgAvatar who={m.via ?? "ci:"} name={ci} dot />;
  const hook = webhookName(m);
  if (hook) return <MsgAvatar who={m.via ?? "webhook:"} name={hook} dot />;
  return m.agent ? (
    <MsgAvatar who={`agent:${m.agent.machine}`} name={m.agent.machine_name || "agent"} account={m.author || undefined} agent={m.agent.machine} face={agentFace(m.agent, led)} live={room ? { room, agent: m.agent } : undefined} dot />
  ) : (
    <MsgAvatar who={m.author || "gone"} name={m.author ? m.name || "someone" : "a deleted account"} account={m.author || undefined} dot />
  );
}

/** Whose agents reach a room, for a host with no header of its own (an
 * issue, a run, the shell's thread drawer): the same chip the chat page
 * has in its header (./agents-chip, #122), alone on a slim line, and no
 * line at all when no agent reaches the room. */
function RoomAgents({ room }: { room: string }) {
  useSubscribe((fn) => chat.subscribe(fn));
  if (!chat.agents(room).length) return null;
  return (
    <div class="room-agents">
      <AgentsChip room={room} />
    </div>
  );
}

/** What a comment on an issue opened on GitHub (M205) says of its copy
 * there, under the box: being sent (the post answers first, and the end
 * comes on chat's stream, Arugula #584), sent, or why not and where it
 * waits. */
function githubNote(g: ChatToGithub | undefined): string[] {
  if (!g) return [];
  if (g.sending) return ["Sending to GitHub, as you…"];
  if (g.sent) return ["Also on GitHub, as you."];
  if (g.draft) return [`Not on GitHub yet: ${g.why ?? "it wasn't sent"} It waits in your drafts, to send from there.`];
  return [`Kept here only: ${g.why ?? "it can't go to GitHub"}`];
}

// ---- the room

function day(at: number): string {
  return new Date(at).toDateString();
}

/** "Today", "Yesterday", or the date, for the line between days. */
function dayLabel(at: number): string {
  const d = new Date(at);
  const today = new Date();
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
  if (d.toDateString() === today.toDateString()) return "Today";
  if (d.toDateString() === yesterday.toDateString()) return "Yesterday";
  return d.toLocaleDateString([], {
    weekday: "long",
    month: "long",
    day: "numeric",
    ...(d.getFullYear() === today.getFullYear() ? {} : { year: "numeric" }),
  });
}

function when(at: number): string {
  return new Date(at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
}

/** The time for the gutter, which is narrower than the head's: "10:42", no AM/PM. */
function whenShort(at: number): string {
  return when(at).replace(/\s?[AP]\.?M\.?$/i, "");
}

function draftOf(key: string): string {
  try {
    return sessionStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
}

function keepDraft(key: string, text: string) {
  try {
    if (text) sessionStorage.setItem(key, text);
    else sessionStorage.removeItem(key);
  } catch {
    // storage refused: the draft lasts while the room is open
  }
}

/** What the room says before anything's in it. */
export type EmptyNote = { title: string; why?: string };
function emptyNote(r: ChatRoom): EmptyNote {
  switch (r.kind) {
    case "channel":
      return r.private
        ? { title: `This is the start of #${r.name}.`, why: "Only the people in it read it. Write @name to notify one of them." }
        : { title: `This is the start of #${r.name}.`, why: "Anyone in the team can join it. Write @name to notify someone." };
    case "dm":
      return {
        title: r.others.length > 1 ? `Just you and ${r.others.map((p) => p.name).join(", ")}.` : `Just you and ${r.with?.name ?? "them"}.`,
        why: "Write @name to bring someone else in.",
      };
    case "pane":
      return { title: "Talk about this pane here.", why: "Whoever may read its thread sees it. Write @name to notify one of them." };
    case "session":
      return { title: "Talk about this session here.", why: "Write @name to notify someone." };
    case "object":
      if (isAgentsRoom(r)) return { title: "This is the start of #agents.", why: "Work across boards: deploys, merge order, holds. Every lead reads it." };
      if (isBoardChannel(r)) return { title: `This is the start of #${r.name}.`, why: "The board's lead, its workers and its people talk here." };
      return { title: "Talk about this here.", why: "Its project's members read it. Write @name to notify one of them." };
    default:
      return { title: "Nothing kept here." };
  }
}

/** Why someone can't write here. */
function readOnly(r: ChatRoom): string {
  if (r.kind === "archive") return "An archive: read only.";
  if (r.archived) return "This channel is archived: read only.";
  if (r.kind === "dm") return "Not enough of the people in it are left in the team: you can read this, not write.";
  return "You can read this room, not write in it.";
}

/** Something shown in a room among its messages, at its time. */
export interface Between {
  key: string;
  at: number;
  el: ComponentChildren;
}

/** A room's messages and what's between them, in time order: each thing
 * before the first message after it, the rest after the last. */
type Row = { m: ChatMessage; x?: undefined } | { x: Between; m?: undefined };

function rowsOf(msgs: ChatMessage[], between: Between[] = []): Row[] {
  const xs = [...between].sort((a, b) => a.at - b.at);
  const out: Row[] = [];
  let i = 0;
  for (const m of msgs) {
    while (i < xs.length && xs[i].at <= m.at) out.push({ x: xs[i++] });
    out.push({ m });
  }
  while (i < xs.length) out.push({ x: xs[i++] });
  return out;
}

/** A room's messages and the box to write in. */
export function RoomBody({
  room,
  phone,
  quote: initialQuote,
  focus,
  name,
  between,
  empty,
  chip,
  embedded,
  still,
  autofocus,
  target,
}: {
  room: ChatRoom;
  phone: boolean;
  quote?: PaneQuote;
  /** In the agent panel: its composer is the kit's (a glow, a round send)
   * with this line under it saying where it goes ("staff room · dust"). */
  target?: string;
  /** Scroll to this message and flash it (a link's `&msg=`). */
  focus?: number;
  /** What the composer calls the room: "Message #general". */
  name: string;
  /** Other things in the room's time order, between its messages: an
   * issue's timeline (M201). */
  between?: Between[];
  /** What the room says before anything's in it, instead of its own. */
  empty?: EmptyNote;
  /** The host's header shows whose agents reach the room (a chip), so the
   * room doesn't repeat it above its messages. */
  chip?: boolean;
  /** Part of a page about something else (an issue's or a run's): its box
   * to write in doesn't take focus, so the page opens at its top (UI audit
   * #144). */
  embedded?: boolean;
  /** Its box to write in doesn't take focus: it was opened by a key that
   * moves through rooms (`j`, `k`), which the next press should reach. */
  still?: boolean;
  /** Its box takes focus when it opens, on a phone and embedded too: it was
   * opened to write in (Tell a board, Arugula #1819). */
  autofocus?: boolean;
}) {
  // Its own composer's handle: a drop on its list, a reply or a quote goes there, not to another room's on the page (Arugula #1645).
  const here = useComposeHandle();
  useSubscribe((fn) => chat.subscribe(fn));
  // "Reply in thread" opens the thread where this room is shown (#106).
  const { nav } = usePlatformApi();
  const tokens = useRoomTokens(room.id);
  useEffect(() => {
    setThreadNav(nav);
  }, [nav]);
  const [error, setError] = useState<string | null>(null);
  const [quote, setQuote] = useState<PaneQuote | undefined>(initialQuote);
  const [dropping, setDropping] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  // A post that comes in while the room is open slides in (kit/news.ts).
  useArrivals(list, "[data-msg]", "data-msg", { scope: room.id, ready: !!chat.messages(room.id), newer: true });
  // The message being edited (↑ in an empty composer picks my last).
  const [editing, setEditing] = useState<number | null>(null);
  // Whether the view is at the newest message, and the last one it was at
  // when it was: the "new messages" button counts what came after.
  const [atBottom, setAtBottom] = useState(true);
  const [seenTo, setSeenTo] = useState(0);
  const loaded = chat.messages(room.id);
  const msgs = loaded?.list ?? null;
  // The red "New" line: the first message after the read mark when the
  // room opened (not mine), kept while it stays open.
  const newFrom = useRef<number | null | undefined>(undefined);
  if (newFrom.current === undefined && msgs) {
    newFrom.current = room.unread > 0 ? (msgs.find((m) => m.seq > room.read && !chat.mine(m) && !m.system && m.via !== "system")?.seq ?? null) : null;
  }
  // Marked unread from a message (#116): the line is there, and stays.
  const newAt = chat.heldAt(room.id) ?? newFrom.current;

  // Who has this room open, to control: this view, not the page; and only
  // while it's on screen (a chat block in another tab isn't).
  const opener = useRef({}).current;
  const shown = useChatShown();
  useEffect(() => {
    if (!shown) return;
    chat.setOpen(room.id, opener);
    return () => chat.setOpen(null, opener);
  }, [room.id, shown]);
  useEffect(() => {
    chat.load(room.id).catch((e: Error) => setError(e.message));
    // Fresh each time it opens: who reads it, and whose agents (M197).
    chat.detailOf(room.id, true).catch(() => {});
    setEditing(null);
    setSeenTo(0);
  }, [room.id]);

  // What's shown is read; the view keeps its place (#965): at the newest, or
  // at the message it was on, whatever loads or resizes (use-anchor).
  const last = msgs?.at(-1)?.seq;
  const focused = useRef<number | null>(null);
  const anchor = useAnchor(list, `chat.scroll.${room.id}`, setAtBottom);
  const prevLast = useRef<{ room: string; seq?: number }>({ room: room.id });
  useLayoutEffect(() => {
    const el = list.current;
    if (!el || !msgs) return;
    if (focus !== undefined && focused.current !== focus) {
      const m = el.querySelector<HTMLElement>(`[data-msg="${focus}"]`);
      if (m) {
        focused.current = focus;
        anchor.open(null);
        m.scrollIntoView({ block: "center" });
        anchor.capture();
        m.classList.add("flash");
        setTimeout(() => m.classList.remove("flash"), 1600);
        return;
      }
      // Further back than what's loaded: fetch older until it's there.
      if (loaded?.older && msgs.length && focus < msgs[0].seq) {
        void chat.older(room.id);
        return;
      }
    }
    const lastMsg = msgs.at(-1);
    if (!anchor.ready()) {
      // A room with something unread opens at the bottom, where its "New"
      // line is; else where it was left.
      const kept = room.unread > 0 || chat.heldAt(room.id) !== undefined ? null : savedAnchor(`chat.scroll.${room.id}`);
      if (kept && "seq" in kept && !msgs.some((m) => m.seq === kept.seq)) {
        // Further back than what's loaded: fetch older until it's there.
        if (loaded?.older && kept.seq < msgs[0].seq) return void chat.older(room.id);
        anchor.open(null);
      } else {
        anchor.open(kept);
      }
    } else if (prevLast.current.room === room.id && prevLast.current.seq !== undefined && last !== undefined && last > prevLast.current.seq && lastMsg && chat.mine(lastMsg)) {
      // Mine: to the bottom, once, with no scroll animation.
      anchor.toBottom();
    }
    prevLast.current = { room: room.id, seq: last };
  }, [last, msgs?.[0]?.seq, focus, !!msgs, room.id]);
  useEffect(() => {
    if (atBottom && last !== undefined) setSeenTo(last);
  }, [atBottom, last]);
  const toNewest = () => anchor.toBottom();
  const current = chat.room(room.id) ?? room;
  useEffect(() => {
    // Scrolled up, what's below isn't read yet: the button says so.
    // A room marked unread on purpose (#116) stays so while it's open.
    const held = chat.heldAt(room.id) !== undefined;
    if (last !== undefined && atBottom && shown && !held && document.visibilityState === "visible" && (current.unread > 0 || last > current.read))
      void chat.read(room.id, last);
  }, [room.id, last, current.unread, atBottom, shown, chat.heldAt(room.id)]);
  // Esc: read it all, and to the newest. Not when something else is using
  // Esc (a menu, a picker, an edit, the mention list, a dialog), and Shift+Esc
  // is everything (rooms.tsx).
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.shiftKey || e.defaultPrevented || e.isComposing || last === undefined) return;
      if (document.querySelector("[data-react-menu], [data-msg-menu], [data-emoji-picker], .mention-pick, .menu, .prompt")) return;
      if ((e.target as Element | null)?.closest(".msg-edit")) return;
      const c = chat.room(room.id);
      if (!c || (c.unread === 0 && c.read >= last && anchor.bottom())) return;
      // Taken: not a step back too (shared/kit/frame/stack.ts).
      e.preventDefault();
      void chat.read(room.id, last).catch(() => {});
      toNewest();
    };
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, [room.id, last]);
  const unseen = msgs ? msgs.filter((m) => m.seq > seenTo && m.deleted === null && !chat.mine(m)).length : 0;
  // My last message that I may rewrite: not an agent's, not an archive's.
  const lastOwn = msgs?.findLast((m) => m.deleted === null && !m.imported && !!m.author && m.author === chat.me);
  // Whose agents need their machine to tell them apart (Arugula #1739).
  const twins = useMemo(() => twinOwners(msgs ?? []), [msgs]);

  const more = () => {
    anchor.capture();
    void chat.older(room.id);
  };

  return (
    <ComposeAt.Provider value={here}>
      <TwinOwners.Provider value={twins}>
        {!chip && <RoomAgents room={room.id} />}
        <div
          class={`thread-list${dropping ? " dropping" : ""}`}
          ref={list}
          // A scrolling list the keyboard can reach and scroll (axe's
          // scrollable-region-focusable): a room with no links in sight has
          // nothing else to Tab to.
          tabIndex={0}
          data-room={room.id}
          onScroll={() => anchor.onScroll()}
          {...(current.writable ? dropTarget(setDropping, (f) => here.current?.attach(f)) : {})}
        >
          {loaded?.older && (
            <button class="chat-older" onClick={more} data-room-older>
              Earlier messages
            </button>
          )}
          {msgs === null && !error && <BlockLoading inline what="the room" />}
          {msgs?.length === 0 && !between?.length && <EmptyState {...(empty ?? emptyNote(current))} />}
          {msgs &&
            rowsOf(msgs, between).map((row, i, rows) => {
              const at = row.m ? row.m.at : row.x.at;
              const before = rows[i - 1];
              const beforeAt = before && (before.m ? before.m.at : before.x.at);
              const newDay = beforeAt === undefined || day(beforeAt) !== day(at);
              const dayLine = newDay && (
                <div class="msg-day" role="separator">
                  <span>{dayLabel(at)}</span>
                </div>
              );
              if (row.x) {
                return (
                  <Fragment key={`x:${row.x.key}`}>
                    {dayLine}
                    {row.x.el}
                  </Fragment>
                );
              }
              const m = row.m;
              // A message follows on from the one before it, unless something
              // else came between them.
              // A system or log line (Arugula #2091) comes between too.
              const prev = !newDay && before?.m && !lineApart(before.m) && !lineApart(m) && m.seq !== newAt ? before.m : undefined;
              return (
                <Fragment key={m.seq}>
                  {dayLine}
                  {m.seq === newAt && (
                    <div class="msg-new" role="separator" data-new-line>
                      <span>New</span>
                    </div>
                  )}
                  <RoomMessage
                    room={current}
                    m={m}
                    prev={prev}
                    reply={(q) => here.current?.reply(q)}
                    setError={setError}
                    editing={editing === m.seq}
                    setEditing={(on) => {
                      setEditing(on ? m.seq : null);
                      // Back to the composer once the edit is saved or cancelled.
                      if (!on) here.current?.focus();
                    }}
                    relative={embedded}
                    tokens={tokens}
                  />
                </Fragment>
              );
            })}
          {!atBottom && (
            <div class="jump-newest">
              <button type="button" data-jump-newest onClick={toNewest}>
                <ArrowIcon dir="down" size="xs" /> {unseen > 0 ? `${unseen} new ${unseen === 1 ? "message" : "messages"}` : "Jump to newest"}
              </button>
            </div>
          )}
        </div>
        {error && <p class="thread-error">{error}</p>}
        {current.writable ? (
          <RoomCompose key={current.id} room={current} phone={phone} quote={quote} setQuote={setQuote} setError={setError} name={name} editLast={lastOwn ? () => setEditing(lastOwn.seq) : undefined} still={embedded || still} autofocus={autofocus} target={target} />
        ) : (
          <p class="thread-note" data-room-readonly>
            {readOnly(current)}
          </p>
        )}
      </TwinOwners.Provider>
    </ComposeAt.Provider>
  );
}

// A composer's handle: what a quote, a reply, a mention or a dropped file
// puts in it. Each room and thread on the page has its own (ComposeAt), so
// one dropped on a pane's thread goes to that thread's reply box, not the
// sidebar's (Arugula #1645). The last room's and thread's are kept here
// too, for what comes from outside a room (fillComposer).
export type ComposeHandle = { current: { reply(text: string): void; focus(): void; attach(files: File[]): void; insert(text: string): void; fill(text: string): void } | null };
const composeRef: ComposeHandle = { current: null };
const threadComposeRef: ComposeHandle = { current: null };

/** The handle of the room or thread a composer, a message or a list is in. */
export const ComposeAt = createContext<ComposeHandle | null>(null);

/** A handle of a room's or thread's own, to give its tree as ComposeAt. */
export function useComposeHandle(): ComposeHandle {
  return useState<ComposeHandle>(() => ({ current: null }))[0];
}

/** Put `text` in the open room's composer, in place of its draft, to edit and send (the Overview's invitation, Lift 9). False with no room open. */
export function fillComposer(text: string): boolean {
  composeRef.current?.fill(text);
  return !!composeRef.current;
}

/** One message: its author and time, its text, the pane it names, and its
 * tools (quote in reply, copy link, edit and delete for its author). */
/** A message's tags drawn as pills (Arugula #1522): its own, by id, else
 * today's names. Every room has its projects' boards' (Arugula #1582). A
 * chief of staff or a lead named by its session (`@dust/cos`, `@jake/cos`)
 * is drawn as the role (Arugula #1653), never the machine's path. */
function useTagged(room: ChatRoom, m: ChatMessage): { tag: (from: string) => { len: number; node: ComponentChildren } | null } {
  const boards = useProjectsBoards(tagProjects(room));
  const led = useLedBoards();
  const api = usePlatformApi();
  const agents = chat.agents(room.id);
  const people = chat.people(room.id);
  return useMemo(() => {
    const t = m as TaggedMessage;
    const title = (b: string) => boardTitle(room.project, b);
    const known = t.tags ?? tagOptions(roomTags(room), boards.map((b) => ({ id: b.id, title: b.title, lead: !!b.lead })), "").map((o) => o.tag);
    const person = (account: string) => people.find((p) => p.account === account)?.name || undefined;
    const tokens = mentionables(api, room.id);
    const find = {
      machine: (word: string) => agents.find((a) => machineHandle(a.machine_name) === word),
      person: (word: string) => tokens.find((p) => p.token === word)?.name,
      lead: (machine: string, session: string) => {
        const name = chatAgentName({ machine, session }, led);
        return name.endsWith(" lead") ? name.slice(0, -" lead".length) : undefined;
      },
    };
    return {
      tag: (from: string) => {
        const at = tagAt(from, known, title, person) ?? roleAt(from, find);
        return at ? { len: at.len, node: <span class="mention" data-tag={at.kind}>@{at.name}</span> } : null;
      },
    };
  }, [m, boards.map((b) => `${b.id}:${b.title}`).join(" "), led.length, agents.length, people.length]);
}

export function RoomMessage({
  room,
  m,
  prev,
  reply,
  setError,
  editing,
  setEditing,
  inThread = false,
  seen,
  relative = false,
  tokens = NO_TOKENS,
}: {
  room: ChatRoom;
  m: ChatMessage;
  prev?: ChatMessage;
  reply: (text: string) => void;
  setError: (e: string | null) => void;
  editing: boolean;
  setEditing: (on: boolean) => void;
  /** Shown in a thread's panel (#106): no thread of its own to open there. */
  inThread?: boolean;
  /** The thread's agents that have read this far and no further (#646). */
  seen?: ChatThreadAgent[];
  /** On a page about something else (an issue's, a run's): the head says
   * how long ago, as the page's timeline does (UI audit #182). */
  relative?: boolean;
  /** The room's people by the token that mentions them (`useRoomTokens`),
   * worked out once by the list, not by each message (#438). */
  tokens?: Map<string, string>;
}) {
  const here = useContext(ComposeAt);
  // An agent's name is its tab (#632), so a post from another of its
  // sessions starts a head of its own rather than reading as the last one's.
  const head =
    !prev ||
    prev.author !== m.author ||
    prev.agent?.machine !== m.agent?.machine ||
    (prev.agent?.session ?? null) !== (m.agent?.session ?? null) ||
    prev.via !== m.via ||
    m.at - prev.at > 5 * 60_000;
  const mine = chat.mine(m);
  // In #agents and a board's channel (Arugula #1522): tags as pills, by id.
  const tagged = useTagged(room, m);
  // Mine or my agent's: I may delete it, not rewrite what an agent said.
  const owned = !!m.author && m.author === chat.me;
  // Its links' cards, and its Docs and boards as chips in its text (Arugula #1749).
  const linked = useLinked(room.id, m.seq, m.text ?? "");
  const chip = useChips(linked.chips);
  const forMe = m.mentions.includes(chat.me);
  // A token reached someone if it names me and I'm mentioned, or names one
  // of the room's people whom control recorded in `mentions` (#438).
  const reached = m.mentions.length ? [...tokens].filter(([, who]) => m.mentions.includes(who)).map(([t]) => t) : [];
  // The same function while it's for the same people: Markdown parses again for a new one.
  const landed = useCallback((t: string) => (chat.isMe(t) ? forMe : reached.includes(t.toLowerCase())), [forMe, reached.join(" ")]);
  // `@geek`, when geek is a machine this message mentions: its icon (#428).
  const heard = m.mentions.filter((x) => x.startsWith("machine:"));
  const machineIcon = useCallback(
    (word: string) =>
      heard.some((id) => chat.agents(room.id).some((a) => `machine:${a.machine}` === id && machineHandle(a.machine_name) === word)) ? <MachineIcon size="xs" /> : null,
    [room.id, heard.join(" ")],
  );
  // Which of its pop-ups is open: the emoji menu, the ⋯ menu, the menu a
  // long-press opens (a sheet on a phone: the emoji row over the items), or
  // the picker that menu's "more…" opens in its place.
  const [panel, setPanel] = useState<"react" | "menu" | "sheet" | "picker" | null>(null);
  const press = useLongPress(() => setPanel("sheet"));
  // A phone's back gesture shuts the sheet (and the picker it hands over to), not the room under it.
  useBackCloses(panel === "sheet" || panel === "picker", () => setPanel(null));
  const msgRef = useRef<HTMLDivElement>(null);
  const moreRef = useRef<HTMLButtonElement>(null);
  const may = mayReact(room, m);
  const name = authorLabel(m);
  const link = usePlatformApi().nav.roomLink(room.id, m.seq, m.parent);
  const close = useCallback(() => setPanel(null), []);
  const ctx = { room, m };
  const thread = inThread ? undefined : hookFor("thread", ctx);
  const save = hookFor("save", ctx);
  const items = itemsOf(ctx, {
    quote: room.writable ? () => reply(m.text || m.quote || "") : undefined,
    copy: () => void navigator.clipboard?.writeText(link).catch(() => {}),
    edit: mine && room.writable ? () => setEditing(true) : undefined,
    remove: owned
      ? () => {
          chat.remove(room.id, m.seq).catch((e: Error) => setError(e.message));
        }
      : undefined,
  });
  // The toolbar has these two as buttons; the long-press menu lists them first.
  const onToolbar: MenuItem[] = [
    ...(thread ? [{ label: "Reply in thread", icon: <ThreadIcon />, run: () => thread.run(ctx), attrs: { "data-msg-thread": "" } }] : []),
    ...(save
      ? [{ label: save.label?.(ctx) ?? "Save for later", icon: <BookmarkIcon on={save.on?.(ctx)} size="md" />, run: () => save.run(ctx), attrs: { "data-msg-save": "", ...(save.on === undefined ? {} : { "aria-pressed": !!save.on(ctx) }) } }]
      : []),
  ];
  // The platform's line (#122), or an agent's log line (Arugula #2091) under
  // the agent's name: small, centered, its links live.
  const log = isLogLine(m);
  if (isSystemLine(m) || (log && m.deleted === null)) {
    return (
      <div class="msg-system" data-msg={m.seq} data-system role="note" data-log-line={log ? "" : undefined}>
        {log && m.agent && <b>{chatAgentName(m.agent)}:</b>}
        <span>
          {lineParts(m.text).map((p, i) =>
            "href" in p ? (
              <a key={i} href={p.href} data-line-link {...(p.href.startsWith("/") ? {} : { target: "_blank", rel: "noopener noreferrer" })}>
                {p.link}
              </a>
            ) : (
              p.text
            ),
          )}
        </span>
        <time title={new Date(m.at).toLocaleString()}>{when(m.at)}</time>
      </div>
    );
  }
  if (m.system) return <SystemLine room={room} m={m} />;
  // Arugula #2219: a call, as one item, with what it posted in its thread.
  if (m.call && m.deleted === null) return <CallItemMessage room={room} m={m} call={m.call} inThread={inThread} />;
  // M257: an agent session's card, drawn live in place of its message.
  if (sessionOf(m) && m.deleted === null) return <SessionCardMessage room={room} m={m} />;
  // Arugula #214: what a session still needs from its asker, as a form.
  if (askOfMessage(m) && m.deleted === null) return <AskMessage room={room} m={m} />;
  if (m.deleted !== null) {
    return (
      <div class="thread-msg first deleted" data-msg={m.seq}>
        <div class="msg-gutter" />
        <div class="msg-body">
          <p class="thread-text dim">This message was deleted.</p>
          {!inThread && <ThreadFooter room={room} m={m} />}
        </div>
      </div>
    );
  }
  // Arugula #215: what an agent session said (its answer, a review), drawn
  // as the session's, apart from people's.
  const said = saidOf(m);
  // Who it went to (Arugula #1560): an icon after the time, or under it in the gutter.
  const receipt = <MentionStatus room={room} m={m} seen={seen} insert={(t) => (here ?? (inThread ? threadComposeRef : composeRef)).current?.insert(t)} />;
  return (
    <div
      class={`thread-msg${head ? " first" : ""}${mine ? " mine" : ""}${forMe ? " for-me" : ""}${m.agent ? " by-agent" : ""}${said ? " by-session" : ""}`}
      data-msg={m.seq}
      data-author={m.author}
      data-agent={m.agent?.machine}
      data-said={said ?? undefined}
      ref={msgRef}
      {...press}
    >
      <div class="msg-gutter">
        {head ? (
          said ? (
            <SaidAvatar ses={said} />
          ) : (
            <AuthorAvatar m={m} room={room.id} />
          )
        ) : (
          <>
            <time class="msg-hover-time" title={new Date(m.at).toLocaleString()}>
              {whenShort(m.at)}
            </time>
            {receipt}
          </>
        )}
      </div>
      <div class="msg-body">
        {head && (
          <div class="thread-head">
            {said ? <SaidHead ses={said} project={room.project} /> : <AuthorName m={m} open tag="span" />}
            {m.imported && (
              <Chip kind="tag" title={`Brought in from its machine's own thread, where it was ${m.imported}'s`}>
                imported
              </Chip>
            )}
            {githubLogin(m) && (
              <Chip kind="tag" title={`Written on GitHub by ${githubLogin(m)}, on the issue this one was opened as there`} data-via="github">
                on GitHub
              </Chip>
            )}
            {ciName(m) && (
              <Chip kind="tag" title="Written by CI from its signed events, not by a person or an agent" data-via="ci">
                CI
              </Chip>
            )}
            {webhookName(m) && (
              <Chip kind="tag" title="Posted through this channel's webhook, not by a person or an agent" data-via="webhook">
                webhook
              </Chip>
            )}
            {m.via && !said && !githubLogin(m) && !ciName(m) && !webhookName(m) && !isArugulaLine(m) && (
              <Chip kind="tag" title={answerVia(m, name)?.title ?? `Posted for ${name} by ${m.via}, where they wrote it`} data-via={m.via}>
                via {answerVia(m, name)?.label ?? m.via}
              </Chip>
            )}
            {relative ? <Time at={m.at} long /> : <time title={new Date(m.at).toLocaleString()}>{when(m.at)}</time>}
            {receipt}
          </div>
        )}
        {!editing && <ReplyTag room={room} m={m} inThread={inThread} />}
        {editing ? (
          <EditBox
            text={m.text}
            done={async (text) => {
              if (text !== null && text !== m.text) {
                try {
                  await chat.edit(room.id, m.seq, text);
                } catch (e) {
                  setError((e as Error).message);
                }
              }
              setEditing(false);
            }}
          />
        ) : (
          // A call's summary (Arugula #1923) draws from its fields.
          m.summary ? (
            <CallSummaryBody room={room} m={m} s={m.summary} />
          ) : (
            m.text && <ChatMarkdown text={unsaid(m.text, linked.chips)} isMe={chat.isMe} landed={landed} machine={machineIcon} tag={tagged.tag} chip={chip} />
          )
        )}
        {m.edited !== null && !editing && <span class="thread-tag" title={new Date(m.edited).toLocaleString()}>(edited)</span>}
        <PinnedMark m={m} />
        <MessageFiles files={m.files} />
        {!editing && m.text && !m.summary && <MessagePreviews room={room.id} about={room.target} seq={m.seq} text={m.text} mine={owned} linked={linked} />}
        {m.pane && <SignIn m={m} />}
        {m.pane && <PaneChip pane={m.pane} quote={m.quote} own={m.agent?.machine === m.pane.machine} />}
        {!m.pane && m.quote && (
          <div class="thread-quote">
            <pre>{m.quote}</pre>
          </div>
        )}
        <ReactionChips room={room} m={m} open={() => setPanel("react")} setError={setError} />
        {!inThread && <ThreadFooter room={room} m={m} />}
      </div>
      <div class={panel === "react" || panel === "menu" ? "msg-tools open" : "msg-tools"} role="toolbar" aria-label="Message actions">
        {may && (
          <>
            {QUICK.slice(0, 3).map((e) => (
              <button
                key={e}
                class="msg-quick bar-btn sq"
                title={`React with ${e}`}
                aria-label={`React with ${e}`}
                aria-pressed={!!m.reactions?.some((c) => c.emoji === e && c.mine)}
                data-tool-quick={e}
                onClick={() => chat.react(room.id, m.seq, e, !m.reactions?.some((c) => c.emoji === e && c.mine)).catch((x: Error) => setError(x.message))}
              >
                {e}
              </button>
            ))}
            <button class="bar-btn sq" title="Add a reaction" aria-label="Add a reaction" aria-expanded={panel === "react"} data-react-button onClick={() => setPanel(panel === "react" ? null : "react")}>
              <ReactIcon />
            </button>
          </>
        )}
        {thread && (
          <IconButton label="Reply in thread" class="bar-btn sq" data-msg-thread onClick={() => thread.run(ctx)}>
            <ThreadIcon />
          </IconButton>
        )}
        {save && (
          <button
            class="bar-btn sq"
            title={save.label?.(ctx) ?? "Save for later"}
            aria-label={save.label?.(ctx) ?? "Save for later"}
            aria-pressed={save.on?.(ctx)}
            data-msg-save
            onClick={() => save.run(ctx)}
          >
            {/* A bookmark, not ☆: that's a room's star (UI audit #169). */}
            <BookmarkIcon on={save.on?.(ctx)} />
          </button>
        )}
        <IconButton label="More actions" class="bar-btn sq" aria-haspopup="menu" aria-expanded={panel === "menu"} data-msg-more ref={moreRef} onClick={() => setPanel(panel === "menu" ? null : "menu")}>
          <MoreIcon size="sm" />
        </IconButton>
      </div>
      {panel === "react" && may && <ReactMenu room={room} m={m} close={close} setError={setError} />}
      {panel === "picker" && may && <ReactPicker room={room} m={m} from={msgRef} close={close} setError={setError} />}
      {(panel === "menu" || panel === "sheet") && (
        <MenuHost
          key={panel}
          show={() => {
            const at = panel === "menu" ? moreRef.current : msgRef.current;
            // The ⋯ lists the items; the long-press one the toolbar's too, under the emoji row.
            const list = panel === "menu" ? items : [...onToolbar, ...(onToolbar.length ? ["separator" as const] : []), ...items];
            const head = panel === "sheet" && may ? <ReactRow room={room} m={m} close={closeMenu} setError={setError} more={() => { closeMenu(); setPanel("picker"); }} /> : undefined;
            return !!at && openMsgMenu(list, at, { head, button: panel === "menu", onClose: close });
          }}
          close={close}
        />
      )}
    </div>
  );
}

/** Whether the caret is inside a ``` block that hasn't closed: Enter there is
 * a new line in the code, and Ctrl/Cmd+Enter sends. */
function inOpenFence(text: string, caret: number): boolean {
  return ((text.slice(0, caret).match(/^ {0,3}(?:```|~~~)/gm) ?? []).length & 1) === 1;
}

function EditBox({ text: start, done }: { text: string; done: (t: string | null) => void }) {
  const [text, setText] = useState(start);
  const input = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.scrollIntoView({ block: "nearest" });
  }, []);
  return (
    <div class="msg-edit">
      <textarea
        ref={input}
        value={text}
        aria-label="Edit message"
        onInput={(e) => setText((e.target as HTMLTextAreaElement).value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            handled(e);
            done(null);
          }
          if (e.key === "Enter" && !e.shiftKey && !e.isComposing && !inOpenFence(text, (e.target as HTMLTextAreaElement).selectionStart)) {
            e.preventDefault();
            done(text.trim() ? text : null);
          }
        }}
      />
    </div>
  );
}

/** The pane a message names, with its quote: opens it where the reader
 * may (control says), else shows only what was quoted. `own`: an agent's
 * post about a pane on its own machine, which was up to post it. */
function PaneChip({ pane, quote, own }: { pane: NonNullable<ChatMessage["pane"]>; quote: string | null; own: boolean }) {
  const api = usePlatformApi();
  useSubscribe((fn) => api.subscribe(fn));
  const where = `%${pane.pane} on ${pane.machine_name || "a machine"}`;
  // One that would open, on a machine that's asleep: marked, not just said
  // on hover.
  const asleep = pane.opens && !machineUp(api, pane.machine);
  const from = (
    <span class="thread-quote-from">
      <span class="chat-pane-ref" data-pane-chip={`${pane.machine}/${pane.pane}`} data-opens={pane.opens ? "1" : "0"} data-asleep={asleep ? "1" : undefined}>
        ↳ {where}
      </span>
      {!pane.opens && <span class="dim"> · not a pane you can open</span>}
      {/* Not on its own machine's agent's post (Arugula #2365): beside a
          turn that failed, "asleep" reads as the cause. Still dimmed, and its
          hover says so. */}
      {asleep && !own && <span class="chat-pane-asleep"> · asleep</span>}
    </span>
  );
  if (!pane.opens) {
    return (
      <div class="thread-quote inert" title="Not a pane you can open: the quote is what was shared">
        {from}
        {quote && <pre>{quote}</pre>}
      </div>
    );
  }
  return (
    <button
      class={asleep ? "thread-quote asleep" : "thread-quote"}
      title={!asleep ? "Show it in the pane" : `${pane.machine_name} is asleep: the quote is all there is for now`}
      aria-label={`Open ${where}`}
      onClick={() => api.goToPane(pane.machine, pane.pane, quote)}
    >
      {from}
      {quote && <pre>{quote}</pre>}
    </button>
  );
}

// ---- writing

/** Whom `@` reaches here, but me, as tokens control resolves: control
 * matches a login, a whole name, or the one word a team's roster calls
 * someone. A name with spaces can't be typed after `@`, so it's their
 * roster word, from the teams this page knows. */
type Mentionable = {
  token: string;
  name: string;
  who: string;
  note?: string;
  /** An agents' room's tag (Arugula #1522). */
  tag?: string;
  /** A machine's (#428), or with `session`, one of its sessions, under it. */
  machine?: string;
  session?: boolean;
  /** Another person's chief of staff (Arugula #1653): their account. Its
   * `machine` is where it runs now, for its dot only. */
  cos?: string;
};

const NO_TOKENS = new Map<string, string>();

/** The room's people, by the token that mentions each (not me), for the
 * messages in one list to share. The same map while the people are. */
export function useRoomTokens(room: string): Map<string, string> {
  const api = usePlatformApi();
  useSubscribe((fn) => api.subscribe(fn));
  const found = mentionables(api, room);
  const key = found.map((p) => `${p.token}\n${p.who}`).join("\n");
  return useMemo(() => new Map(found.map((p) => [p.token, p.who])), [key]);
}

function mentionables(api: PlatformApi, room: string): Mentionable[] {
  const out: Mentionable[] = [];
  const words = new Map<string, string>();
  for (const t of api.teams()) for (const m of t.roster.members) if (m.name) words.set(m.account, m.name);
  for (const p of chat.people(room)) {
    if (p.account === chat.me || !p.name) continue;
    const name = p.name.trim();
    const token = (/\s/.test(name) ? (words.get(p.account) ?? mentionToken(name)) : name).toLowerCase();
    if (token) out.push({ token, name: p.name, who: p.account });
  }
  return out;
}

/** The most rows of machines and their sessions `@` lists (#428). */
const MACHINE_ROWS = 12;

/** A machine's dot (#428): lit while control has its daemon connected. */
function MachineDot({ machine }: { machine: string }) {
  useSubscribe((fn) => presence.subscribe(fn));
  const state = presence.machine(machine) ? "online" : "offline";
  return <span class={`presence-dot presence-${state}`} data-presence={state} title={state} role="img" aria-label={state} />;
}

export function RoomCompose({
  room,
  phone,
  quote,
  setQuote,
  setError,
  name,
  editLast,
  thread,
  threadAgents,
  still,
  autofocus,
  target,
}: {
  room: ChatRoom;
  phone: boolean;
  quote?: PaneQuote;
  setQuote: (q: PaneQuote | undefined) => void;
  setError: (e: string | null) => void;
  name: string;
  /** Edit my last message (↑ in an empty box), if I have one. */
  editLast?: () => void;
  /** Writes a reply in the thread of this message (#106), with a draft of
   * its own and "Also send to the channel". */
  thread?: { parent: number };
  /** The agents in that thread: a message chooses who it wakes (#647). */
  threadAgents?: ChatThreadAgent[];
  /** Doesn't take focus when it opens (`RoomBody`'s `embedded`). */
  still?: boolean;
  /** Takes focus when it opens, whatever `phone` and `still` say (`RoomBody`'s). */
  autofocus?: boolean;
  /** The kit Composer's look, with this line under it (`RoomBody`'s `target`). */
  target?: string;
}) {
  const key = thread ? `chat.draft:thread:${room.id}:${thread.parent}` : `chat.draft:room:${room.id}`;
  const own = useContext(ComposeAt);
  const last = thread ? threadComposeRef : composeRef;
  const [also, setAlso] = useState(false);
  // Who it wakes, once chosen: until then the thread's lead (#647).
  const [chosen, setChosen] = useState<string[] | null>(null);
  const [text, setText] = useState(() => draftOf(key));
  const [sending, setSending] = useState(false);
  const [pick, setPick] = useState(0);
  const [missed, setMissed] = useState<string[]>([]);
  // My last post's comment on its way to GitHub (M205): what the post said,
  // until the stream says how its send ended.
  const [toGithub, setToGithub] = useState<{ seq: number; github: ChatToGithub } | null>(null);
  const notes = [...missed, ...githubNote(toGithub ? (chat.githubOf(room.id, toGithub.seq) ?? toGithub.github) : undefined)];
  const [picking, setPicking] = useState(false);
  const [emoji, setEmoji] = useState(false);
  const [dropping, setDropping] = useState(false);
  const files = useAttachments(room.id, setError, key);
  // "Notify anyway" (#115): for the next message only.
  const [anyway, setAnyway] = useState(false);
  const paused = room.kind === "dm" && !!room.with?.dnd;
  // Quoting reads a pane on a machine of yours: none, no button.
  const api = usePlatformApi();
  useSubscribe((fn) => api.subscribe(fn));
  useSubscribe((fn) => chat.subscribe(fn));
  const canQuote = !thread && !!api.quote?.can();
  const QuotePicker = api.quote?.Picker;
  const input = useRef<HTMLTextAreaElement>(null);
  useEffect(() => keepDraft(key, text), [key, text]);
  useEffect(() => {
    if (autofocus || (!phone && !still)) input.current?.focus();
  }, [phone, still, autofocus]);
  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    // Measured with its box held at its height, so the list above never
    // grows for the moment it's "auto" and the browser pulls its scroll up
    // (Arugula #1616).
    const box = el.parentElement;
    if (box) box.style.minHeight = `${box.offsetHeight}px`;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, innerHeight * 0.4)}px`;
    if (box) box.style.minHeight = "";
  }, [text]);
  // Before it's drawn: a drop on its list as soon as it shows finds it.
  useLayoutEffect(() => {
    const h: ComposeHandle["current"] = {
      reply(q: string) {
        setText((t) => `${q.split("\n").map((l) => `> ${l}`).join("\n")}\n${t}`);
        input.current?.focus();
      },
      focus: () => input.current?.focus(),
      attach: files.add,
      // At the end, after a space, with the caret after it (#1167).
      insert(t: string) {
        setText((x) => `${x}${x && !/\s$/.test(x) ? " " : ""}${t}`);
        placeCaret(Infinity, true);
      },
      fill(t: string) {
        setText(t);
        placeCaret(Infinity, true);
      },
    };
    for (const at of [own, last]) if (at) at.current = h;
    return () => {
      for (const at of [own, last]) if (at?.current === h) at.current = null;
    };
  }, [files.add, own]);

  const caret = input.current?.selectionStart ?? text.length;
  // Esc shuts the lists until what's before the caret changes; the next Esc
  // leaves the box (Arugula #1615).
  const [shut, setShut] = useState<string | null>(null);
  const lists = shut !== text.slice(0, caret);
  const typing = lists ? /(?:^|[^\w])@([\w./-]*)$/.exec(text.slice(0, caret)) : null;
  // Ask after every machine at once, so the dots are known by the first `@`.
  const agents = chat.agents(room.id);
  const hearing = agents.filter((a) => a.mentionable).map((a) => a.machine);
  useEffect(() => {
    for (const m of hearing) presence.machine(m);
  }, [hearing.join(" ")]);
  const led = useLedBoards();
  const people = mentionables(api, room.id);
  // Another person's chief of staff (Arugula #1653), by account: where its
  // word clashes with a machine's, it's the one offered.
  const chiefs = cosMentions(people, agents);
  const personWords = new Set(people.map((p) => p.token));
  const machineOptions: Mentionable[] = typing
    ? machineMentions(agents, typing[1])
        .filter((m) => !personWords.has(m.token.split("/")[0]!))
        .slice(0, MACHINE_ROWS)
        .map((m) => {
          const a = agents.find((x) => x.machine === m.machine)!;
          // A session by what it is (Arugula #1582): "Design lift lead", not its tab.
          const name = m.session ? chatAgentName({ machine: m.machine, session: m.name }, led) : m.name;
          return { token: m.token, name, who: "", machine: m.machine, session: m.session, note: m.session ? `@${m.token}` : a.owner === chat.me ? "yours" : a.owner_name };
        })
    : [];
  // Tags, first, by id: an agents' room's @channel, @here, @cos and each
  // board's lead (Arugula #1522); any other room's, a reply's too, its
  // projects' boards' leads (Arugula #1582).
  const tagKind = roomTags(room);
  const tagRoom: RoomTags | null = tagKind === "room" ? null : tagKind;
  const boards = useProjectsBoards(tagProjects(room));
  const tagBoards = boards.filter((b) => !b.closed_at).map((b) => ({ id: b.id, title: b.title, lead: !!b.lead }));
  const tags = !tagRoom || !thread ? tagOptions(tagKind, tagBoards, typing ? typing[1] : "") : [];
  const typed = typing ? typing[1].toLowerCase() : "";
  const options: Mentionable[] = typing
    ? [
        ...tags.map((o) => ({ token: o.tag.text, name: `@${o.tag.text}`, who: "", note: o.note, tag: o.tag.kind })),
        // Each person, then their chief of staff (Arugula #1653).
        ...people
          .filter((p) => p.token.startsWith(typed) || p.name.toLowerCase().startsWith(typed) || `${p.token}/cos`.startsWith(typed))
          .slice(0, 6)
          .flatMap((p): Mentionable[] => {
            const c = chiefs.find((x) => x.account === p.who);
            const row = c && { token: c.token, name: c.name, who: "", note: `@${c.token}`, machine: c.machine, cos: c.account };
            if (typed.includes("/")) return row && c.token.startsWith(typed) ? [row] : [];
            return row ? [p, row] : [p];
          }),
        // The machines whose agents hear this room, and their recent sessions (#428).
        ...machineOptions,
        // `@channel` and `@here` after the people (#114).
        ...(tagRoom && !thread ? [] : broadcastOptions(typing[1]).map((b) => ({ token: b.token, name: `@${b.token}`, who: "", note: b.note }))),
      ]
    : [];
  const whole = !!typing && options.some((p) => p.token === typing[1].toLowerCase());
  const choose = (token: string) => {
    const start = caret - typing![1].length;
    setText(`${text.slice(0, start)}${token} ${text.slice(caret)}`);
    setPick(0);
    placeCaret(start + token.length + 1, true);
  };

  // Where the caret goes once a change to the text has drawn: right after the
  // render, not on the next frame, which a page in the background doesn't
  // get until something else draws it (and which then moved a later caret).
  const caretAfter = useRef<{ at: number; focus: boolean } | null>(null);
  const placeCaret = (at: number, focus: boolean) => {
    caretAfter.current = { at, focus };
  };
  // What the lists offer is read off the caret as it's drawn: once it has
  // moved, draw again, or an Enter straight after a pick picks again.
  const [, caretMoved] = useState(0);
  useLayoutEffect(() => {
    const c = caretAfter.current;
    const el = input.current;
    if (!c || !el) return;
    caretAfter.current = null;
    el.setSelectionRange(c.at, c.at);
    if (c.focus) el.focus();
    caretMoved((n) => n + 1);
  }, [text]);

  // `:jo` after a space or at the start: the shortcodes that begin so (two
  // letters, so a time like 10:3 doesn't ask). The table loads on the first.
  const coloned = lists ? /(?:^|[^\w:]):([\w+-]{2,})$/.exec(text.slice(0, caret)) : null;
  const table = useEmoji(!!coloned);
  const emojis = coloned && table && !options.length ? findEmoji(table, coloned[1], 8) : [];
  const chooseEmoji = (char: string) => {
    const start = caret - coloned![1].length - 1;
    rememberEmoji(char);
    setText(`${text.slice(0, start)}${char} ${text.slice(caret)}`);
    setPick(0);
    placeCaret(start + char.length + 1, true);
  };
  // From the picker: at the caret as it was when the picker opened (the box
  // has lost focus by the pick, and its selection with it in some browsers),
  // then just after each pick.
  const at = useRef<{ from: number; to: number } | null>(null);
  const emojiButton = useRef<HTMLButtonElement>(null);
  const openEmoji = () => {
    // A press on the button just shut the picker: this click is the same tap.
    if (pressedShut(emojiButton.current)) return;
    // The box blurred on the button's press and kept where it was (onBlur):
    // by the click, a rerender may have moved its caret to the end.
    const el = input.current;
    if (el && document.activeElement === el) at.current = { from: el.selectionStart, to: el.selectionEnd };
    setEmoji((v) => !v);
  };
  const insert = (char: string) => {
    const from = Math.min(at.current?.from ?? text.length, text.length);
    const to = Math.min(at.current?.to ?? from, text.length);
    at.current = { from: from + char.length, to: from + char.length };
    setText(`${text.slice(0, from)}${char}${text.slice(to)}`);
    // A phone keeps the keyboard down: the picker stays for the next one.
    if (!phone) setEmoji(false);
    placeCaret(from + char.length, !phone);
  };

  const send = async () => {
    if (sending || files.busy || (!text.trim() && !quote && !files.items.length)) return;
    if (files.ids === null) {
      setError("A file didn't upload: remove it, or wait for it");
      return;
    }
    // A big room is woken only on purpose (#114).
    if (usesBroadcast(text) && chat.people(room.id).length > BROADCAST_CONFIRM_OVER) {
      const n = chat.people(room.id).length - 1;
      if (!confirm(`This notifies ${n} people. Send it?`)) return;
    }
    setSending(true);
    setError(null);
    setMissed([]);
    setToGithub(null);
    try {
      const posted = thread
        ? await chat.reply(room.id, thread.parent, text, also, files.ids, threadAgents?.length ? targets(wakes(threadAgents, chosen, text, chat.agents(room.id))) : undefined)
        : await chat.post(room.id, text, quote, files.ids, paused && anyway, tagsIn(text, [...tagOptions(tagKind, tagBoards, ""), ...chiefs.map((c) => ({ tag: c.tag, note: "" }))]));
      // `@wake` names a chip here, though it's no machine or person to control.
      const reached = new Set((threadAgents ?? []).map((a) => sessionSlug(a.name)));
      // A tag's first word is no one control knows: the tag says who.
      for (const o of tagOptions(tagKind, tagBoards, "")) reached.add(o.tag.text.split(/\s+/)[0]!.toLowerCase());
      setMissed(posted.unreached.filter((w) => !reached.has(w.toLowerCase())).map((w) => `Nobody here called ${w} can read this room`));
      setChosen(null);
      setToGithub(posted.github ? { seq: posted.seq, github: posted.github } : null);
      setText("");
      chat.composed(room.id, thread?.parent);
      setQuote(undefined);
      setAlso(false);
      files.clear();
      setAnyway(false);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setSending(false);
      input.current?.focus();
    }
  };

  const kit = target !== undefined;
  const cannot = sending || files.busy || (!text.trim() && !quote && !files.items.length);
  const tools = (
    <>
      {canQuote && (
        <button type="button" class="compose-tool bar-btn sq" title="Quote lines from a pane" aria-label="Quote a pane" aria-pressed={picking} data-quote-pane onClick={() => setPicking((p) => !p)}>
          <QuotePaneIcon />
        </button>
      )}
      <AttachButton add={files.add} />
      <button type="button" class="compose-tool bar-btn sq" title="Emoji" aria-label="Emoji" aria-pressed={emoji} data-emoji-button ref={emojiButton} onClick={openEmoji}>
        <ReactIcon size="md" />
      </button>
    </>
  );
  return (
    <form
      class={`thread-compose${dropping ? " dropping" : ""}`}
      {...dropTarget(setDropping, files.add)}
      onKeyDown={attachKey}
      onSubmit={(e) => {
        e.preventDefault();
        void send();
      }}
    >
      {!thread && <TypingLine room={room.id} />}
      {notes.map((n) => (
        <p key={n} class="thread-note unreached">
          {n}
        </p>
      ))}
      {picking && QuotePicker && (
        <QuotePicker
          close={() => setPicking(false)}
          take={(q) => {
            setQuote(q);
            setPicking(false);
            input.current?.focus();
          }}
        />
      )}
      {options.length > 0 && (
        // In an agents' room, the box holds the delivery rule under the list.
        <div class={tagRoom ? "mention-pick" : "mention-pop"} data-tag-list={tagRoom ?? undefined}>
        <ul class={tagRoom ? "mention-tags" : "mention-pick"} role="listbox" aria-label="People to mention">
          {options.map((p, i) => (
            <li
              key={p.who || p.token}
              role="option"
              data-mention-machine={p.machine && !p.session && !p.cos ? p.token : undefined}
              data-mention-session={p.session ? p.token : undefined}
              data-mention-cos={p.cos}
              data-tag-option={p.tag}
              aria-selected={i === pick % options.length}
              class={`${i === pick % options.length ? "picked" : ""}${p.machine && !p.cos ? ` mention-machine-row${p.session ? " in-session" : ""}` : ""}${p.machine && !presence.machine(p.machine) ? " offline" : ""}`.trim()}
              onMouseDown={(e) => {
                e.preventDefault();
                choose(p.token);
              }}
            >
              {p.cos ? (
                <MsgAvatar who={p.cos} name={p.name} account={p.cos} agent={p.machine} face={COS_FACE} />
              ) : p.machine ? (
                p.session ? (
                  <span class="mention-session-gap" aria-hidden="true" />
                ) : (
                  <span class="avatar-wrap mention-machine-icon">
                    <MachineIcon size="lg" />
                    <MachineDot machine={p.machine} />
                  </span>
                )
              ) : p.who ? (
                <MsgAvatar who={p.who} name={p.name} account={p.who} />
              ) : (
                <span class="mention-all" aria-hidden="true">@</span>
              )}
              <b>{p.who || p.machine ? p.name : `@${p.token}`}</b>
              <span>{p.note ?? `@${p.token}`}</span>
            </li>
          ))}
        </ul>
          {tagRoom === "agents" && !thread && (
            <p class="mention-rule" data-tag-rule>
              {TAG_RULE}
            </p>
          )}
        </div>
      )}
      {paused && (
        <p class="thread-note compose-paused" data-compose-paused>
          {room.with?.name} has paused notifications.
          <button type="button" class="link" aria-pressed={anyway} data-notify-anyway onClick={() => setAnyway((v) => !v)}>
            {anyway ? "Will notify anyway" : "Notify anyway"}
          </button>
        </p>
      )}
      {emoji && <EmojiPicker from={emojiButton} pick={insert} close={() => setEmoji(false)} />}
      {emojis.length > 0 && (
        <ul class="mention-pick emoji-pick" role="listbox" aria-label="Emoji">
          {emojis.map((e, i) => (
            <li
              key={e.char}
              role="option"
              aria-selected={i === pick % emojis.length}
              class={i === pick % emojis.length ? "picked" : ""}
              onMouseDown={(ev) => {
                ev.preventDefault();
                chooseEmoji(e.char);
              }}
            >
              <span class="emoji-char">{e.char}</span>
              <b>:{e.names[0]}:</b>
            </li>
          ))}
        </ul>
      )}
      {threadAgents && <ToRow agents={threadAgents} chosen={chosen} setChosen={setChosen} text={text} room={agents} />}
      <div class={kit ? "k-composer" : canQuote ? "compose-box with-tools" : "compose-box"} data-kit={kit ? "composer" : undefined}>
        {quote && (
          <div class="thread-quote pending" data-quote-pending>
            <span class="thread-quote-from">
              ↳ %{quote.pane} on {machineName(api, quote.machine, "a machine")}
            </span>
            <pre>{quote.text}</pre>
            <IconButton label="Don't quote it" onClick={() => setQuote(undefined)}>
              <CloseIcon size="sm" />
            </IconButton>
          </div>
        )}
        <AttachChips items={files.items} remove={files.remove} />
        <textarea
          ref={input}
          class={kit ? "k-composer-field" : undefined}
          rows={1}
          value={text}
          aria-label={thread ? "Reply in thread" : `Message ${name}`}
          placeholder={thread ? "Reply…" : `Message ${name}`}
          onBlur={(e) => {
            const t = e.currentTarget as HTMLTextAreaElement;
            at.current = { from: t.selectionStart, to: t.selectionEnd };
          }}
          onPaste={(e) => {
            // A screenshot on the clipboard is a file; text pastes as text.
            const pasted = filesOf(e.clipboardData);
            if (!pasted.length) return;
            e.preventDefault();
            files.add(pasted);
          }}
          onInput={(e) => {
            // What became of the last comment's copy on GitHub stays, as
            // its end may come while the next is being written.
            setMissed([]);
            const v = (e.target as HTMLTextAreaElement).value;
            setText(v);
            // Never while it's empty; the store holds it to one in 3 s.
            // An `@arugula` being written warms the project's box (M262);
            // in a reply thread that's all the ping is.
            if (!v.trim()) chat.composed(room.id, thread?.parent);
            else chat.typing(room.id, warmsIn(room.kind) && asksArugula(v), thread?.parent);
          }}
          onKeyDown={(e) => {
            const n = options.length || emojis.length;
            if (n && e.key === "Escape" && !e.isComposing) {
              handled(e);
              setShut(text.slice(0, caret));
              return;
            }
            if (n && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
              e.preventDefault();
              setPick((p) => (p + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
              return;
            }
            if (emojis.length && (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey && !e.isComposing))) {
              e.preventDefault();
              chooseEmoji(emojis[pick % emojis.length].char);
              return;
            }
            if (options.length && (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey && !whole))) {
              e.preventDefault();
              choose(options[pick % options.length].token);
              return;
            }
            // Slack's: ↑ with nothing written (and nothing quoted) edits the last one.
            if (e.key === "ArrowUp" && !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey && !e.isComposing && !text && !quote && editLast) {
              e.preventDefault();
              editLast();
              return;
            }
            if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
              // In a ``` block Enter writes the next line; Ctrl/Cmd+Enter sends.
              if (!(e.ctrlKey || e.metaKey) && inOpenFence(text, caret)) return;
              e.preventDefault();
              void send();
            }
          }}
        />
        {kit ? (
          <div class="k-composer-foot">
            {tools}
            <span class="k-composer-to m-meta">{target}</span>
            <button class="k-composer-send" type="submit" title="Send (Enter; Shift+Enter for a new line)" aria-label="Send" disabled={cannot}>
              <ArrowIcon dir="up" />
            </button>
          </div>
        ) : (
          <>
            {tools}
            <button class="compose-send primary" type="submit" title="Send (Enter; Shift+Enter for a new line)" aria-label="Send" disabled={cannot}>
              <SendIcon />
            </button>
          </>
        )}
      </div>
      {thread && (
        <label class="thread-also" data-thread-also>
          <input type="checkbox" checked={also} onChange={(e) => setAlso((e.currentTarget as HTMLInputElement).checked)} />
          Also send to {room.kind === "channel" || isAgentRoom(room) ? `#${room.name}` : room.kind === "dm" ? "the conversation" : "the room"}
        </label>
      )}
    </form>
  );
}
