// Link previews under a message (#108): a link to one of our own objects
// (an issue, a PR the team mirrors, a run, a deploy, a workspace, a board)
// is a small live card, a board's the board at a glance; any other link is its Open Graph card, read by control
// so this browser never contacts the site. Control draws them for the
// reader (a link to something they can't see has no card), and takes the
// message numbers, not the links: one request answers for every message
// that wants a card in the next moment (`request`).
//
// A card is the object as it is now. While the room is open the cards
// that show an object are asked for again every `REFRESH` ms, so an issue
// that closes changes its card without a reload.
//
// An ask's link (Arugula #1581) is the ask itself, answerable here: the
// row's ask as Needs you draws it (`NeedRow`), answered through its board
// as the row and Needs you answer it, so the row, Needs you and the
// asking agent's wake-up all follow. It's read again when its board
// changes (answered anywhere), and answered, it's the receipt: its question,
// the answer and who gave it. It's a card as wide as the others: the row's
// list measures its own width (a container), so in a column that fits its
// cards to their content it would have none, and show only its mark (#1593).
// It's chat's `NeedCard` (Arugula #2192): it leads with its board and its
// row's number, and outside the board's own channel offers Open on its
// board. A board ask's own message (`ask:ask_…`, its link in its text) is
// that card alone (`BoardAskMessage`).
//
// A Doc's or a board's link, and its bare id (`pdc_…`, `brd_…`), is drawn
// in the message's text as a chip of its kind's icon and its title now
// (Arugula #1749): control answers them with the cards (`chips`), by what
// the message wrote, for the reader alone. Someone who can't see it gets
// none, and the plain link or id stays, with nothing of it said.

import type { ComponentChildren } from "preact";
import { useEffect, useMemo, useState } from "preact/hooks";
import { platformFetch, refusalOf } from "../maintenance";
import { Time } from "../ui/time";
import "../boards/bar.css";
import { askNeed, epicLine } from "../boards/text";
import { boards } from "../boards/store";
import { chat } from "../chat-store";
import { ForgeRef } from "../kit/forge-ref";
import type { NeedOption } from "../kit/need-row";
import type { BoardAnsweredAsk, BoardAsk, ChatMessage, ChatRoom } from "../proto";
import { ChevronIcon, CloseIcon, IssueIcon } from "../ui/icons";
import { isPrState, PrMark, type PrState } from "../kit/pr-mark";
import { StateMark, type State } from "../kit/state-mark";
import { boardAskSource, clock, opensBoard } from "./ask-need";
import { NeedCard } from "./need-card";

export type Tone = "open" | "done" | "bad" | "wait" | "off";

export type Preview =
  | {
      kind: "object";
      url: string;
      what: string;
      title: string;
      state: string;
      tone: Tone;
      who: string | null;
      at: number;
      /** Its id as people say it (`arugula#3071`, `#12`), and a PR's checks, from a cloud that sends them (Arugula #1629). */
      id?: string | null;
      checks?: "running" | "passed" | "failed" | null;
    }
  | {
      kind: "board";
      url: string;
      title: string;
      goal: string | null;
      done: number;
      review: number;
      doing: number;
      total: number;
      needs_you: number;
      lead: string | null;
      closed: boolean;
      note: string | null;
      at: number;
    }
  | { kind: "ask"; url: string; board: string; board_title: string; issue: number | null; ask: BoardAsk; answered: BoardAnsweredAsk | null }
  | { kind: "web"; url: string; site: string; title: string; description: string; image: string | null };

/** A Doc or a board a message names (Arugula #1749): `ref` is what it wrote,
 * a link without its fragment or a bare id; `url` its page. */
export type LinkChip = { ref: string; kind: "doc" | "board"; id: string; title: string; url: string };

/** What control says of one message's links: its cards and its chips. */
export type Linked = { cards: Preview[]; chips: LinkChip[] };
const NONE: Linked = { cards: [], chips: [] };

// Polled, not pushed: a card's object changes in tables that know nothing of
// chat, and finding the rooms whose messages link to it would be a search of
// message text at every issue, run and deploy change. The cards are small
// reads of tables we already have, so a gentler minute does.
const REFRESH = 60_000;
const enc = encodeURIComponent;

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await platformFetch(path, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: "same-origin",
  });
  const j = (await res.json().catch(() => ({}))) as T & { error?: string };
  if (!res.ok) throw new Error(refusalOf(res.status, j, `HTTP ${res.status}`));
  return j;
}

// ---- batching: one request per room per moment

const waiting = new Map<string, Map<number, Array<(p: Linked) => void>>>();
let timer: ReturnType<typeof setTimeout> | undefined;

/** The cards and chips of one message, asked together with every other
 * message asked for in the next 40 ms in the same room. None on any
 * failure: a link that can't be unfurled is the plain link. */
export function request(room: string, seq: number): Promise<Linked> {
  return new Promise((done) => {
    const r = waiting.get(room) ?? new Map<number, Array<(p: Linked) => void>>();
    r.set(seq, [...(r.get(seq) ?? []), done]);
    waiting.set(room, r);
    timer ??= setTimeout(flush, 40);
  });
}

type Answer = { previews: Record<string, Preview[]>; chips?: Record<string, LinkChip[]> };

function flush() {
  timer = undefined;
  const batch = [...waiting];
  waiting.clear();
  for (const [room, seqs] of batch) {
    const all = [...seqs.keys()];
    for (let i = 0; i < all.length; i += 50) {
      const part = all.slice(i, i + 50);
      // A control from before chips (Arugula #1749) sends none.
      call<Answer>("GET", `/api/chat/rooms/${enc(room)}/previews?seqs=${part.join(",")}`)
        .catch((): Answer => ({ previews: {} }))
        .then((got) => {
          for (const seq of part) for (const done of seqs.get(seq) ?? []) done({ cards: got.previews[String(seq)] ?? [], chips: got.chips?.[String(seq)] ?? [] });
        });
    }
  }
}

/** Whether a message's text might have a link worth asking about, or a
 * Doc's or a board's id. */
export function mayLink(text: string): boolean {
  return /https?:\/\/|\b(?:pdc|brd)_[0-9a-f]{8}/i.test(text);
}

/** A link without its fragment, normalised the way control's link reading
 * does (WHATWG URLs both), or null when it isn't one. */
export function bare(link: string): string | null {
  try {
    const u = new URL(link);
    u.hash = "";
    return u.href;
  } catch {
    return null;
  }
}

/** Where a card goes: the link as the message wrote it (Arugula #879). Control
 * reads and matches links without their fragment, so a card's `url` has
 * none; but a shared Doc's key is its link's fragment (`#k=…`, which never
 * reaches a server), and without it the Doc says its link is broken. So a
 * card whose link the message wrote with a fragment opens that. */
export function asWritten(text: string, url: string): string {
  const want = bare(url);
  if (want === null) return url;
  for (const m of text.matchAll(/https?:\/\/[^\s<>()"`]+/gi)) {
    // A sentence's last mark isn't the link's, as the message's own link
    // ends (ui/markup.tsx). Not `_`: a Doc's key may end in one.
    const link = m[0].replace(/[.,;:!?'"]+$/, "");
    if (link.includes("#") && bare(link) === want) return link;
  }
  return url;
}

// ---- the cards

/** One message's cards and chips, read for its links and asked again
 * while there's something to keep current; `again` asks now. */
export function useLinked(room: string, seq: number, text: string): Linked & { again: () => void } {
  const [got, setGot] = useState<Linked>(NONE);
  const wants = mayLink(text);
  const again = () => void request(room, seq).then(setGot);
  useEffect(() => {
    if (!wants) {
      setGot(NONE);
      return;
    }
    let live = true;
    const ask = () => void request(room, seq).then((p) => live && setGot(p));
    ask();
    // Only while there's an object to keep current, and only when seen.
    const t = setInterval(() => {
      if (document.visibilityState === "visible") ask();
    }, REFRESH);
    return () => {
      live = false;
      clearInterval(t);
    };
  }, [room, seq, text, wants]);
  return { ...got, again };
}

/** The chips a message's text draws (Arugula #1749), for `ChatMarkdown`'s
 * `chip`: by the link as written (its fragment kept, a shared Doc's key)
 * or the bare id. Undefined with none, so the text renders as it was. */
export function useChips(chips: LinkChip[]): ((ref: string) => ComponentChildren) | undefined {
  return useMemo(() => {
    if (chips.length === 0) return undefined;
    const by = new Map(chips.map((c) => [c.ref, c]));
    return (ref: string) => {
      const link = /^https?:/i.test(ref);
      const c = by.get(link ? (bare(ref) ?? ref) : ref);
      if (!c) return null;
      return <ForgeRef of={{ kind: c.kind }} title={c.title} href={link ? ref : c.url} here data-link-chip={c.kind} data-id={c.id} />;
    };
  }, [chips]);
}

/** A message's text without the title it wrote before a chip that says it
 * (Arugula #2445): "Chief of staff notes · Ana (pdc_…)" is the chip alone,
 * not its title twice. A title the chip doesn't say (the Doc was renamed)
 * stays. */
export function unsaid(text: string, chips: LinkChip[]): string {
  const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return chips.reduce((t, c) => {
    const at = /^https?:/i.test(c.ref) ? `${esc(c.ref)}(?:#[^\\s)]*)?` : esc(c.ref);
    return t.replace(new RegExp(`${esc(c.title)}\\s*\\(\\s*(${at})\\s*\\)`, "g"), "$1");
  }, text);
}

/** The cards to draw under a message: one per link, so a board whose link
 * is a chip in the text has no card too (Arugula #1749). Its asks' cards,
 * and issues' and PRs', stay. A board with no chip (a control that sends
 * none yet) keeps its card, drawn with the card's own styles only: it
 * goes once every control sends chips. */
export function shown({ cards, chips }: Linked): Preview[] {
  const chipped = new Set(chips.map((c) => c.ref));
  return cards.filter((c) => c.kind !== "board" || !chipped.has(c.url));
}

/** The cards under one message, as `useLinked` read them. `mine`: its
 * author, who may remove them. `about`: what its room is about (its
 * `target`: a board's channel's board). */
export function MessagePreviews({ room, about, seq, text, mine, linked }: { room: string; about?: string | null; seq: number; text: string; mine: boolean; linked: Linked & { again: () => void } }) {
  const [removed, setRemoved] = useState(false);
  const { again: ask } = linked;
  const cards = shown(linked);
  if (!mayLink(text) || removed || cards.length === 0) return null;
  return (
    <div class="link-cards" data-link-cards>
      {cards.map((card) => {
        // #879: the link as written, a Doc's key with it.
        const c = { ...card, url: asWritten(text, card.url) };
        return c.kind === "object" ? <ObjectCard key={card.url} c={c} /> : c.kind === "board" ? <BoardCard key={card.url} c={c} /> : c.kind === "ask" ? <AskCard key={card.url} c={c} about={about} again={ask} /> : <WebCard key={card.url} c={c} />;
      })}
      {mine && (
        <button
          class="link-card-remove"
          title="Remove the preview from this message, for everyone"
          data-link-card-remove
          onClick={() => {
            setRemoved(true);
            call("POST", `/api/chat/rooms/${enc(room)}/messages/${seq}/previews`, { hidden: true }).catch(() => setRemoved(false));
          }}
        >
          <CloseIcon size="xs" /> Remove preview
        </button>
      )}
    </div>
  );
}

/** A card's tone as a state's mark (Arugula #1629): never colour alone. */
const TONE_MARK: Record<string, State> = { open: "working", done: "done", bad: "failing", wait: "waits", off: "idle" };

function ObjectCard({ c }: { c: Extract<Preview, { kind: "object" }> }) {
  const pr = c.what === "pull request" && isPrState(c.state);
  // A PR wears GitHub's mark and colour (#1566), an issue its own; the rest their state's mark and word.
  const mark = pr ? (
    <PrMark state={c.state as PrState} checks={c.checks ?? undefined} size="xs" word={c.state} data-link-card-state />
  ) : c.what === "issue" ? (
    <span class="link-card-issue" data-closed={c.tone === "off" || c.tone === "done" ? "" : undefined} data-link-card-state>
      <IssueIcon size="xs" />
      {c.state}
    </span>
  ) : (
    <span class="link-card-mark" data-link-card-state>
      <StateMark state={TONE_MARK[c.tone] ?? "idle"} word={`${c.what} ${c.state}`} />
    </span>
  );
  return (
    <a class="link-card object" href={c.url} data-link-card-object data-what={c.what} data-tone={c.tone}>
      <span class="link-card-top">
        {mark}
        {c.id && <span class="m-id link-card-id">{c.id}</span>}
      </span>
      <span class="link-card-title">{c.title}</span>
      <span class="link-card-meta">
        {c.who ? `${c.who} · ` : ""}
        <Time at={Math.min(c.at, Date.now())} />
      </span>
    </a>
  );
}

function BoardCard({ c }: { c: Extract<Preview, { kind: "board" }> }) {
  // The board's own words and segments; `proven` is the board page's, not the card's.
  const e = epicLine({ ...c, proven: 0 });
  return (
    <a class="link-card object" href={c.url} data-link-card-object data-what="board" data-link-card-board>
      <span class="link-card-top">
        <span class="link-card-what">Board</span>
        {c.closed && (
          <span class="link-card-mark" data-link-card-state>
            <StateMark state="done" word="closed" />
          </span>
        )}
      </span>
      <span class="link-card-title">{c.title}</span>
      {c.goal && <span class="link-card-desc" data-link-card-goal>{c.goal}</span>}
      {c.total > 0 && (
        <span class="board-bar" role="progressbar" aria-valuemin={0} aria-valuemax={c.total} aria-valuenow={c.done} aria-label={`${c.done} of ${c.total} done`}>
          {e.segments.map((s) => (
            <i key={s.lane} data-lane={s.lane} style={{ width: `${s.pct}%` }} />
          ))}
        </span>
      )}
      <span class="link-card-meta" data-link-card-progress>
        {c.total > 0 ? `${c.done} of ${c.total} done` : "No work yet"}
        {c.needs_you > 0 && <b data-link-card-needs-you>{` · ${c.needs_you} need you`}</b>}
      </span>
      {c.lead && <span class="link-card-meta" data-link-card-lead>Led by {c.lead}</span>}
      {c.closed && c.note && <span class="link-card-desc" data-link-card-note>{c.note}</span>}
    </a>
  );
}

/** An ask (Arugula #1581): its row's `NeedRow`, open while it waits and
 * answered through its board; answered, the receipt. `about` is what the
 * room it's drawn in is about: in its board's own channel there's no Open. `again` reads the
 * message's cards again: after an answer here, and when its board changes. */
function AskCard({ c, about, again }: { c: Extract<Preview, { kind: "ask" }>; about?: string | null; again: () => void }) {
  const [said, setSaid] = useState<string | null>(null);
  useEffect(() => chat.onObject(c.board, again), [c.board]);
  const done = c.answered;
  const answer = (o: NeedOption) =>
    void boards.answer(c.board, c.ask.id, o.id ? { option: o.id } : { text: o.label }).then(
      () => (setSaid(null), again()),
      (e: Error) => setSaid(e.message),
    );
  // A withdrawn ask's receipt says so, with why (Arugula #1627).
  const withdrawn = done?.kind === "withdrawn";
  const receipt = done ? { what: done.answer, by: done.answered_by, at: clock(done.answered_at), note: withdrawn ? done.note || undefined : undefined } : undefined;
  // Its row's number is in where it's from, so not again after it.
  const need = { ...askNeed(c.ask, undefined, Date.now()), source: boardAskSource(c.board_title, c.issue) };
  return (
    <div class="link-card" data-link-card-ask={c.ask.id} data-ask-state={done ? (withdrawn ? "withdrawn" : "answered") : "open"}>
      <NeedCard
        need={need}
        label={`Asked on ${c.board_title}`}
        onAnswer={done || !c.ask.can_answer ? undefined : answer}
        receipt={receipt}
        go={
          opensBoard(about, c.board) ? (
            <a class="link" href={c.url} data-link-card-open>
              Open on its board <ChevronIcon dir="right" />
            </a>
          ) : undefined
        }
      />
      {said && (
        <p class="bad" role="alert" data-link-card-said>
          {said}
        </p>
      )}
    </div>
  );
}

/** A board ask's own message (`ask:ask_…`, Arugula #2192): the card of the
 * ask its text links to, alone. Until it's read, or for a reader who can't
 * see the ask (control sends no card), the message's text, dim. */
export function BoardAskMessage({ room, m, ask }: { room: ChatRoom; m: ChatMessage; ask: string }) {
  const linked = useLinked(room.id, m.seq, m.text);
  const card = linked.cards.find((c): c is Extract<Preview, { kind: "ask" }> => c.kind === "ask" && c.ask.id === ask);
  if (!card) {
    return (
      <p class="session-ask-done dim" data-ask={m.seq} data-ask-state="loading">
        {m.text}
      </p>
    );
  }
  return (
    <div class="link-cards" data-ask={m.seq}>
      <AskCard c={{ ...card, url: asWritten(m.text, card.url) }} about={room.target} again={linked.again} />
    </div>
  );
}

function WebCard({ c }: { c: Extract<Preview, { kind: "web" }> }) {
  return (
    <a class="link-card web" href={c.url} target="_blank" rel="noopener noreferrer nofollow" data-link-card-web>
      <span class="link-card-text">
        <span class="link-card-what">{c.site}</span>
        <span class="link-card-title">{c.title || c.url}</span>
        {c.description && <span class="link-card-desc">{c.description}</span>}
      </span>
      {c.image && <img class="link-card-image" src={c.image} alt="" loading="lazy" referrerpolicy="no-referrer" />}
    </a>
  );
}

// ---- the team's switch

/** A team owner's switch for web previews in the team's rooms. Object
 * cards stay: they fetch nothing. */
export function WebPreviewsSwitch({ team, toast }: { team: string; toast: (m: string) => void }) {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => {
    call<{ web: boolean }>("GET", `/api/chat/teams/${enc(team)}/previews`)
      .then((r) => setOn(r.web))
      .catch(() => setOn(null));
  }, [team]);
  if (on === null) return null;
  return (
    <label class="chat-setting" data-web-previews>
      <input
        type="checkbox"
        role="switch"
        class="sw-switch"
        checked={on}
        onChange={(e) => {
          const web = (e.currentTarget as HTMLInputElement).checked;
          call("PUT", `/api/chat/teams/${enc(team)}/previews`, { web }).then(
            () => setOn(web),
            (err: Error) => toast(err.message),
          );
        }}
      />{" "}
      Preview web links
    </label>
  );
}
