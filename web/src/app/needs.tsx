// The Inbox's items as kit `NeedRow`s, answered in place (Lift 4, #1480;
// Lift 6d, #1486): what the Overview's Needs you (this project's slice) and
// the Inbox (every project's) share. A row expands in place and answers
// there: an approval or a to-do through the Inbox (`POST /api/inbox/{id}`,
// its `choice` and a to-do's note), a pane's permission, question, form
// (its own form, Arugula #1654) or gate (Approve, and Expire for a chant
// gate, #1546; a decision point's choices) through its machine, a board's
// ask as its board's card does (`POST /api/boards/{id}/asks/{ask}/answer`,
// #1580: its why and the recommended option read from its board). Every
// row has Open, to its source (`whereOf`, Arugula #1654). A pane's ask this
// page only watches (remote input off on its machine, say) offers no answer,
// and says why (Arugula #1860).
// Answered, a row stays as a dim receipt until you leave the page, so the
// list doesn't jump; a to-do's says its note as control kept it, read from
// its card's record (#1462), never from what was typed or a live event.
//
// The keys (where the page gives the list them: `keyed`) are the screen's, in the one key table: `j` `k` move (and open
// the row, and peek its asker where the screen has a panel), `e` expands,
// `a` `x` answer, `D` is a to-do's Done (in the open row, focused: #1593),
// `n` the next thing that needs you, `↵` opens it where it lives (through
// the back stack: `esc` comes back). On the Overview's canvas (`below`,
// Arugula #2475) `j` past the last row goes on into what's under the list
// (its boards), `k` from the top of those comes back up, and `n` is the
// next ask (work.need's key, as in a work section).

import type { ComponentChildren, JSX } from "preact";
import { useContext, useEffect, useRef, useState } from "preact/hooks";
import type { BoardRow, ChatAsk, InboxItem } from "../shared/proto";
import { askNeed } from "../shared/boards/text";
import { boards } from "../shared/boards/store";
import { Button } from "../shared/kit/button";
import { NeedRow, type Need, type NeedOption, type Receipt } from "../shared/kit/need-row";
import type { State } from "../shared/kit/state-mark";
import { isPrState, PrMark } from "../shared/kit/pr-mark";
import { control } from "../shared/controls";
import { useBindings, type Binding } from "../shared/keys";
import { platformFetch } from "../shared/maintenance";
import { needAge } from "../shared/needs-you";
import type { Ask } from "../shared/ask";
import { clock, todoReceipt } from "../shared/chat/ask-card";
import { GuidedCardBody, type GuidedChoice } from "../shared/chat/guided-card";
import type { GuidedFile } from "../shared/proto";
import type { Fleet, FleetPane } from "../shell/fleet";
import { act, kindOf, readableCommand, reasonOf, whatItDoes } from "../shell/fleet-model";
import { pointOf } from "../shell/ui/point-choices";
import type { PanelTarget } from "../shared/kit/panel-key";
import { permissionTarget } from "../shell/ui/answer-card";
import { ChevronIcon } from "../shared/ui/icons";
import { answerItem, forTeammate, markItem, memberName, reloadInbox } from "../platform/inbox";
import { names } from "../platform/links";
import { go, pathOf } from "../platform/router";
import { atTab, seenTab } from "../shared/place-layout";
import { usePlatformApi, type PlatformApi } from "../shared/platform-api";
import { openReview, REVIEW_KINDS, ReviewHere, type ShowHere } from "../shared/review-open";

/** Kinds that are alerts, not asks (#1393): the Inbox lists them, uncounted; Needs you doesn't. */
export const ALERTS = new Set(["checks_failed", "run_failed", "agent_failed"]);

/** The word a row says of its kind. */
const KIND: Record<string, string> = {
  agent_ask: "ask",
  board_ask: "ask",
  permission: "permission",
  approval: "approval",
  deploy_approval: "approval",
  changes_requested: "changes",
  todo: "todo",
  review_request: "review",
  mention: "mention",
  assigned: "assigned",
  dm: "message",
  thread_news: "thread",
  checks_failed: "check",
  run_failed: "run",
  agent_failed: "agent",
};

/** Needs you's items: the Inbox's decisions and the reviews asked of you (Arugula #1654), its order. */
export const needsOf = (items: InboxItem[]): InboxItem[] => items.filter((i) => (i.group === "decide" || i.kind === "review_request") && !i.done_at && !ALERTS.has(i.kind));

/** Needs you's one count, the same on every page (Arugula #1654): what's yours and counted, to-dos too. */
export const needsCount = (items: InboxItem[], me: string | null | undefined): number => needsOf(items).filter((i) => i.counts && !forTeammate(i, me)).length;

/** Whose a pane is: null for yours, else a name. A teammate's is theirs; a
 * team's box or a hosted session is its starter's, else the team's name
 * (#1392). */
export function paneOwner(fleet: Fleet, p: FleetPane): string | null {
  if (p.person.kind === "me") return null;
  const name = p.person.kind === "person" && !fleet.host(p.host)?.hosted ? p.person.name : (p.owner ?? p.person.name);
  return name === fleet.me ? null : name;
}

/** Whose a pane is, as the panel and a machine's page treat it: yours, or a
 * team's box or the project's hosted one where you may steer it, to write
 * to; a teammate's own, to watch. */
export function yours(fleet: Fleet, p: FleetPane): boolean {
  if (p.person.kind === "me") return true;
  if (p.person.kind === "team" || fleet.host(p.host)?.hosted) return fleet.role(p) !== "viewer";
  return false;
}

/** Why the reader can't answer a pane's ask here (Arugula #1860): this page
 * only watches its session, so an answer would be refused. Remote input off
 * on its machine is what holds it there more often than not: then that's
 * said, with what turns it on. */
export function heldWhy(fleet: Fleet, p: FleetPane): ComponentChildren | null {
  if (fleet.role(p) !== "viewer") return null;
  if (fleet.clientOf(p.host)?.features?.remote_input === false)
    return (
      <>
        Remote input is off on <b>{p.host}</b>; <code>arugulad sharing remote-input on</code> there turns it on
      </>
    );
  return "You're watching this session, so you can't answer it here";
}

/** A session's name as Arugula names an agent: its agent and title
 * (`Claude Code · #983 cloud half`); anything else, what it runs. */
export function sessionName(p: FleetPane): string {
  const what = whatItDoes(p);
  if (kindOf(p) !== "agent") return what;
  const cmd = p.info.command ?? "";
  const agent = cmd && readableCommand(cmd) !== cmd ? readableCommand(cmd) : "";
  return agent && what !== agent ? `${agent} · ${what}` : what;
}

/** A pane's tab: its session on its machine (by control's id, else its name here). */
export function paneTarget(fleet: Fleet, p: FleetPane, role: "lead" | "worker" | "agent", title?: string): PanelTarget {
  return { kind: "agent", role, machine: fleet.host(p.host)?.id ?? p.host, ...(p.session ? { session: p.session.name } : {}), pane: p.id, title: title ?? sessionName(p) };
}

/** The pane an item is about (a `pane` subject, #1431), if this page has it. */
export function paneOfItem(fleet: Fleet | null, i: InboxItem): FleetPane | undefined {
  const s = i.subject;
  if (!fleet || s.type !== "pane" || !s.machine || !s.pane) return undefined;
  const id = s.pane.replace(/^%/, "");
  return fleet.panes.find((p) => String(p.id) === id && (p.host === s.machine || fleet.host(p.host)?.id === s.machine));
}

/** How a row answers: its options, and what each does. */
interface Answering {
  options: NeedOption[];
  /** Its asker takes your own words too: "Something else…", sent as an option with no id (Arugula #2048). */
  typed?: boolean;
  send(o: NeedOption, note?: string): Promise<void>;
}

/** A pane's ask, answered on its machine: a permission's Allow or Deny, a
 * single question's options. A form, or several questions, opens its pane. */
function paneAnswer(fleet: Fleet, p: FleetPane, ask: Ask): Answering | null {
  const run = async (action: "allow" | "deny" | "answer", extra = {}) => {
    const err = await act(fleet, [p], action, { id: ask.id, ...extra });
    if (err) throw new Error(err);
  };
  if (ask.kind === "permission")
    return {
      options: [
        { id: "allow", label: "Allow" },
        { id: "deny", label: "Deny" },
      ],
      send: (o) => run(o.id as "allow" | "deny"),
    };
  const q = ask.kind === "questions" && ask.questions?.length === 1 ? ask.questions[0] : null;
  if (!q || q.multiSelect) return null;
  // Your own words are its Other box's, as the pane's form sends them.
  return {
    options: q.options.map((o) => ({ id: o.label, label: o.label })),
    typed: true,
    send: (o) => run("answer", { content: o.id ? { question_0: o.id } : { question_0_custom: o.label } }),
  };
}

/** An agent block's approval, which its reason carries (no hook draws it
 * as a terminal's ask): Allow or Deny, on its machine. */
function approvalAnswer(fleet: Fleet, p: FleetPane): Answering | null {
  const a = reasonOf(p)?.ask;
  if (a?.what !== "approve" || !a.id) return null;
  return {
    options: [
      { id: "allow", label: "Allow" },
      { id: "deny", label: "Deny" },
    ],
    send: async (o) => {
      const err = await act(fleet, [p], o.id as "allow" | "deny", { id: a.id });
      if (err) throw new Error(err);
    },
  };
}

/** A pane waiting at a gate, answered on its machine, as the phone's sheet
 * does (#1546): Approve, and Expire where its machine offers it; a decision
 * point (#621), its choices. */
function gateAnswer(fleet: Fleet, p: FleetPane): Answering | null {
  const r = reasonOf(p);
  if (r?.kind !== "gate" || !r.gate) return null;
  const run = async (action: "allow" | "expire" | "answer", extra = {}) => {
    const err = await act(fleet, [p], action, extra);
    if (err) throw new Error(err);
  };
  const point = pointOf(r.gate);
  if (point) return { options: point.choices.map((c) => ({ id: c.value, label: c.label })), send: (o) => run("answer", { content: { answer: o.id } }) };
  return {
    options: [{ id: "allow", label: "Approve" }, ...(r.actions.includes("expire") ? [{ id: "expire", label: "Expire" }] : [])],
    send: (o) => run(o.id as "allow" | "expire"),
  };
}

/** An answered to-do's receipt from its record: its card's ask (`GET
 * /api/chat/rooms/{room}/asks/{seq}`, the item's subject), which keeps
 * its note (#1462). None when it can't be read; the receipt then says the
 * answer alone. */
async function todoRecord(i: InboxItem): Promise<Partial<Receipt> | null> {
  const { room, seq } = i.subject;
  if (!room || seq === undefined) return null;
  try {
    const r = await platformFetch(`/api/chat/rooms/${encodeURIComponent(room)}/asks/${seq}`, { credentials: "same-origin" });
    return r.ok ? todoReceipt((await r.json()) as ChatAsk) : null;
  } catch {
    return null;
  }
}

/** What answering `i` with `what` left: you, now, and a to-do's record. */
export async function receiptOf(i: InboxItem, what: string): Promise<Receipt> {
  const record = i.kind === "todo" ? await todoRecord(i) : null;
  return { what, by: "you", at: clock(Date.now()), ...record };
}

/** The asker's block a to-do names (its subject's machine and `pane`,
 * whatever its type): its pane, where this page has it, else a panel's tab
 * for it, which says its session ended once its machine says it's gone. */
export function askerOf(fleet: Fleet, i: InboxItem): { pane?: FleetPane; target?: PanelTarget } {
  const { machine, pane } = i.subject;
  const id = Number(String(pane ?? "").replace(/^%/, ""));
  if (i.kind !== "todo" || !machine || !pane || !Number.isInteger(id)) return {};
  const p = fleet.panes.find((x) => x.id === id && (x.host === machine || fleet.host(x.host)?.id === machine));
  return p ? { pane: p } : { target: { kind: "agent", role: "agent", machine, pane: id, title: i.from.name ?? i.from.agent ?? "its agent" } };
}

/** How an item answers here, if it can. */
function answering(fleet: Fleet | null, i: InboxItem): Answering | null {
  const board = i.subject.board;
  if (i.answer?.via === "board_answer" && board)
    return {
      options: i.answer.options.map((o) => ({ id: o, label: o })),
      typed: true,
      send: (o) => boards.answer(board, i.id, o.id ? { option: o.id } : { text: o.label }).then(() => {}),
    };
  if (i.answer && (i.answer.via === "card" || i.answer.via === "todo") && i.answer.options.length)
    return { options: i.answer.options.map((o) => ({ id: o, label: o })), send: (o, note) => answerItem(i.id, o.id, i.kind === "todo" ? note : undefined) };
  const p = paneOfItem(fleet, i);
  const ask = p?.info.ask as Ask | null | undefined;
  if (!p || !fleet) return null;
  return ask ? paneAnswer(fleet, p, ask) : (gateAnswer(fleet, p) ?? approvalAnswer(fleet, p));
}

/** Where a row says it is: its card (`#1443`), the chief of staff, a room, or not on a card. */
function placeOf(i: InboxItem, fleet: Fleet | null): string {
  if (i.from.name?.startsWith("Chief of staff")) return "chief of staff";
  // Its number where the title has one; else a plain word, never the kind's own name (#1567).
  if (i.subject.type === "issue" || i.subject.type === "pr" || i.subject.type === "board_row")
    return /#\d+/.exec(i.title)?.[0] ?? (decides(i) ? { issue: "issue", pr: "PR", board_row: "" }[i.subject.type] : "");
  if (i.subject.type === "pane") {
    const p = paneOfItem(fleet, i);
    return p?.info.on_issue?.issue ?? "not on a card";
  }
  return i.subject.type === "room" ? "" : (i.from.name ?? "");
}

/** How the cloud starts an approval's or a to-do's why line. */
const WHY = "Why: ";

/** An item that is the reader's to decide: amber, and answered here. */
const decides = (i: InboxItem) => i.group === "decide" && !ALERTS.has(i.kind);

/** The row's words for an item. */
function needOf(i: InboxItem, me: string | null | undefined, fleet: Fleet | null, a: Answering | null): Need {
  const p = paneOfItem(fleet, i);
  const ask = p?.info.ask as Ask | null | undefined;
  const lines = i.lines?.length ? i.lines : ask?.kind === "permission" ? [permissionTarget(ask)] : ask?.questions?.[0]?.question && ask.questions[0].question !== i.title ? [ask.questions[0].question] : i.snippet ? [i.snippet] : [];
  // A to-do's how is its last line with newlines in it (#1467): the well's.
  const how = i.kind === "todo" ? lines.find((l) => l.includes("\n")) : undefined;
  // An approval's or a to-do's `Why: …` line is its why (Arugula #2226): drawn under its label.
  const why = i.kind === "todo" || KIND[i.kind] === "approval" ? lines.find((l) => l.startsWith(WHY)) : undefined;
  return {
    kind: KIND[i.kind] ?? i.kind,
    title: i.title,
    from: i.from,
    // What isn't a decision (a mention, a review, an alert) is no one's ask: neutral.
    for: forTeammate(i, me) ? memberName(i.for!) : decides(i) ? "you" : "",
    subject: { kind: i.subject.type, id: placeOf(i, fleet), url: i.subject.url },
    lines: lines.filter((l) => l !== how && l !== why),
    why: why?.slice(WHY.length).trim() || undefined,
    answer: a ? { via: i.kind === "todo" ? "todo" : "card", options: a.options, typed: a.typed } : undefined,
    escalated: i.escalated,
    how,
    age: needAge(i.since),
  };
}

/** The mark of a row that isn't an ask or a wait: a PR's GitHub mark with its checks, when the platform says them (Arugula #1629); else an alert fails, and what names you is quiet. */
const markOf = (i: InboxItem): State | JSX.Element | undefined => {
  const pr = i.subject.type === "pr" && i.subject.pr_state && isPrState(i.subject.pr_state) ? i.subject.pr_state : null;
  if (pr && !decides(i)) {
    const checks = i.subject.checks === "running" || i.subject.checks === "passed" || i.subject.checks === "failed" ? i.subject.checks : undefined;
    return <PrMark state={pr} checks={checks} size="sm" data-inbox-pr={pr} />;
  }
  return ALERTS.has(i.kind) ? "failing" : decides(i) ? undefined : "idle";
};

/** Opens what an item is about, where it lives: a path here (through the
 * back stack, so `esc` comes back), else its page on GitHub. What only
 * names you is seen once opened. */
export function openItem(i: InboxItem, api?: Pick<PlatformApi, "openForge" | "goToPane">, here?: ShowHere | null) {
  looked(i);
  const url = whereOf(i);
  // A teammate's card has no address (Arugula #1469): nothing opens.
  if (!url) return;
  if (!decides(i) && !i.seen_at) void markItem(i.id, { seen: true }).catch(() => {});
  const github = () => window.open(url, "_blank", "noopener,noreferrer");
  // A PR that wants your review opens to review it here (Arugula #1789), on
  // the place you're on (Arugula #2368); with no machine of yours to open it
  // on, its page on GitHub.
  if (reviews(i) && api?.openForge) return void openReview(api, url, undefined, here).catch(github);
  if (url.startsWith("/")) go(url);
  else github();
}

/** Whether an item is a PR to review in Arugula (Arugula #1789): one whose review is asked, or whose changes were. */
export const reviews = (i: InboxItem) => i.subject.type === "pr" && REVIEW_KINDS.has(i.kind) && /^https:\/\//.test(i.subject.url);

/** A tab an agent put in front of you (`for_you`), opened from its row:
 * seen, so its item goes everywhere (Arugula #1680). */
function looked(i: InboxItem) {
  const { place, tab } = i.subject;
  if (i.kind === "for_you" && place && tab) void seenTab(place, tab).then((ok) => ok && reloadInbox());
}

/** Where Open goes, its source (Arugula #1654): a board's ask, its row on
 * its board, where its Needs you shows it open (#1580); what an agent put
 * in a tab for you, its place's page at that tab (#1882); a pane's prompt or a
 * to-do, its agent on its machine; an approval, the staff room at its card;
 * anything else (a PR, an issue, a deploy, a Doc), its address. A teammate's
 * card has no address (Arugula #1469), and goes nowhere. */
export function whereOf(i: InboxItem): string {
  const { board, project, id, machine, pane, room, seq, url } = i.subject;
  if (!url) return "";
  if (i.kind === "board_ask" && board && project) return `${pathOf({ page: "board", project, board }, names)}#row=${encodeURIComponent(id)}`;
  if (i.kind === "for_you" && i.subject.tab && url.startsWith("/")) return atTab(url, i.subject.tab);
  const n = Number(String(pane ?? "").replace(/^%/, ""));
  if ((i.subject.type === "pane" || i.kind === "todo") && machine && pane && Number.isInteger(n)) return pathOf({ page: "find", what: "machines", at: { at: "machine", machine, pane: n } }, names);
  if ((i.kind === "approval" || i.kind === "todo") && project && room && seq !== undefined) return pathOf({ page: "chat", project, room, msg: seq }, names);
  return url;
}

/** Open's words, where whereOf goes (Arugula #2226): so it reads as a way there, not an answer. */
function goWords(i: InboxItem): string {
  const { board, machine, pane, room, seq } = i.subject;
  if (i.kind === "board_ask" && board) return "Open on its board";
  if (i.kind === "for_you" && i.subject.tab) return "Open its tab";
  if ((i.subject.type === "pane" || i.kind === "todo") && machine && pane) return "Open its pane";
  if ((i.kind === "approval" || i.kind === "todo") && room && seq !== undefined) return "Open in chat";
  return "Open";
}

/** Whether a row offers Open: every row with a source (Arugula #1654), answered here or not. */
export const opens = (i: InboxItem) => !!whereOf(i);

/** A tab on this page that an item waits in (a `for_you` tab, Lift 9): its number, and the way there. */
export interface Tabbed {
  n: number;
  go: () => void;
  /** What its row's kind says, where the page shows no numbered tabs (the Overview, Arugula #2475); default `tab N`. */
  word?: string;
}

/** What's under the list on the Overview's canvas (Arugula #2475): its
 * boards, which `j` goes on into past the last row, and `k` comes back up
 * from. */
export interface Below {
  /** Focus is down there now: the list's `j` `k` are its. */
  on: () => boolean;
  /** Focus is on its first row: `k` comes back up into the list. */
  atTop: () => boolean;
  /** Go down into it; whether there was anything to go to. */
  enter: () => boolean;
}

/** How long an answered row shows its ✓ before it leaves the list. */
const RECEIPT_MS = 3000;

/** A list of the Inbox's rows, answered in place, and its keys. `peek` is
 * told of the row the keys move to; `goes`, the footer shows `↵`'s chip
 * (where going there is the point: the Inbox). Give `order` the rows as
 * they're drawn, every render. */
export function useNeeds({ me, fleet, toast, peek, goes, tabOf, keyed = true, refOf, below }: { me: string | null | undefined; fleet: Fleet | null; toast: (text: string) => void; peek?: (i: InboxItem) => void; goes?: boolean; tabOf?: (i: InboxItem) => Tabbed | null; keyed?: boolean; refOf?: (i: InboxItem) => string | undefined; below?: Below }) {
  const api = usePlatformApi();
  const here = useContext(ReviewHere);
  // Answered rows stay where they were, as receipts, for a few seconds, then leave (Arugula #1827).
  const [receipts, setReceipts] = useState<ReadonlyMap<string, { item: InboxItem; receipt: Receipt }>>(new Map());
  const [open, setOpen] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  // What was dismissed or answered here, by its id and when it was asked: a later ask with the same id still shows.
  const [gone, setGone] = useState<ReadonlyMap<string, number>>(new Map());
  // A board ask's row, as its board reads it (by the ask's id): its why and recommendation (#1580).
  const [asked, setAsked] = useState<ReadonlyMap<string, BoardRow>>(new Map());
  // Each read board's title, by its id: who a closed ask is from (Arugula #2226).
  const [boardTitles, setBoardTitles] = useState<ReadonlyMap<string, string>>(new Map());
  const reading = useRef(new Set<string>());
  const leaving = useRef(new Set<ReturnType<typeof setTimeout>>());
  useEffect(() => () => leaving.current.forEach(clearTimeout), []);

  /** An answered row, as its receipt, until it leaves on its own. */
  const answered = (i: InboxItem, receipt: Receipt) => {
    setReceipts((m) => new Map(m).set(i.id, { item: i, receipt }));
    const t = setTimeout(() => {
      leaving.current.delete(t);
      setGone((g) => new Map(g).set(i.id, i.since));
      setReceipts((m) => {
        const next = new Map(m);
        next.delete(i.id);
        return next;
      });
    }, RECEIPT_MS);
    leaving.current.add(t);
  };

  /** The server's list without what was dismissed, with the answered ones kept in their place. */
  const kept = (live: InboxItem[]) => [...live.filter((i) => !receipts.has(i.id) && gone.get(i.id) !== i.since), ...[...receipts.values()].map((r) => r.item)].sort((a, b) => a.since - b.since);

  const pick = (i: InboxItem | undefined, expand = true) => {
    if (!i) return;
    setSelected(i.id);
    if (expand) setOpen(i.id);
    // The page's peek as it is now: the keys are bound once, before its machines are reached.
    now.current.peek?.(i);
    // Focused, so its answer's keys are pressed in it, not wherever focus was left:
    // at once, so a quick `j a` answers it (#1593's rule reads focus), and again
    // once it has drawn open, in case the row was drawn anew.
    const focus = (again: boolean) => {
      // Again, only where focus stayed in a list of needs: a quick `j` may already have gone on (into the Overview's boards).
      const at = document.activeElement;
      if (again && at && at !== document.body && !at.closest("[data-need-item]")) return;
      const el = document.querySelector(`[data-need-item="${CSS.escape(i.id)}"]`);
      el?.scrollIntoView({ block: "nearest" });
      el?.querySelector<HTMLElement>(":scope > .k-row-line")?.focus({ preventScroll: true });
    };
    focus(false);
    requestAnimationFrame(() => focus(true));
  };

  async function answer(i: InboxItem, a: Answering, o: NeedOption, note?: string) {
    if (busy) return;
    setBusy(i.id);
    try {
      await a.send(o, note);
      // Gone from every page's list at once, not only this one's.
      reloadInbox();
      const receipt = await receiptOf(i, i.kind === "board_ask" ? o.id || o.label : o.label);
      answered(i, receipt);
      setOpen(null);
    } catch (e) {
      toast(`Couldn't answer it: ${(e as Error).message}`);
    } finally {
      setBusy(null);
    }
  }

  /** A guided session's card (Arugula #2243), filed or put off from its
   * row's body: what's refused stays on the card, in its words. */
  async function fileGuided(i: InboxItem, choice: GuidedChoice, file?: GuidedFile) {
    await answerItem(i.id, choice, undefined, file);
    reloadInbox();
    answered(i, await receiptOf(i, choice === "Approve" ? "Filed" : choice === "Dismiss" ? "Dismissed" : "Put off"));
    setOpen(null);
  }

  /** A pane's form, or its several questions, answered or skipped in its row, on its machine (Arugula #1654). */
  async function answerForm(i: InboxItem, p: FleetPane, form: Ask, action: "answer" | "deny", content?: Record<string, unknown>) {
    if (busy || !fleet) return;
    setBusy(i.id);
    try {
      const err = await act(fleet, [p], action, { id: form.id, ...(content ? { content } : {}) });
      if (err) throw new Error(err);
      reloadInbox();
      const receipt = await receiptOf(i, action === "answer" ? "answered" : "skipped");
      answered(i, receipt);
      setOpen(null);
    } catch (e) {
      toast(`Couldn't answer it: ${(e as Error).message}`);
    } finally {
      setBusy(null);
    }
  }

  async function dismiss(i: InboxItem) {
    if (busy) return;
    setBusy(i.id);
    try {
      await markItem(i.id, { done: true });
      setGone((g) => new Map(g).set(i.id, i.since));
    } catch (e) {
      toast(`Couldn't dismiss it: ${(e as Error).message}`);
    } finally {
      setBusy(null);
    }
  }

  // The keys read the list as it is now.
  const now = useRef({ rows: [] as InboxItem[], selected, open, receipts, peek, tabOf, below });
  now.current = { ...now.current, selected, open, receipts, peek, tabOf, below };
  /** Open it: a tab an agent put it in, on this page (Lift 9), else where it is. */
  const goTo = (i: InboxItem) => {
    const t = now.current.tabOf?.(i);
    if (t) (looked(i), t.go());
    else openItem(i, api, here);
  };
  const find = (id: string | null) => now.current.rows.find((i) => i.id === id);
  const at = () => now.current.rows.findIndex((i) => i.id === now.current.selected);
  /** The open row, when focus is in it (#1593): an answer's key is pressed in
   * a row opened on purpose (a click on it, `j`, `k`), never in one left
   * open while you went on reading or typing elsewhere. */
  const answerable = () => {
    const id = now.current.open;
    const el = id ? document.querySelector(`[data-need-item="${CSS.escape(id)}"]`) : null;
    return el?.contains(document.activeElement) ? el : null;
  };
  const press = (n: number) => answerable()?.querySelector<HTMLButtonElement>(`[data-answer="${n}"]`)?.click();
  const step = (by: number) => {
    const r = now.current.rows;
    const i = at();
    // Past the last row, on into what's under the list.
    if (by > 0 && (!r.length || i === r.length - 1) && now.current.below?.enter()) return;
    if (!r.length) return;
    pick(r[i === -1 ? (by > 0 ? 0 : r.length - 1) : Math.min(r.length - 1, Math.max(0, i + by))]);
  };
  const under = () => !!now.current.below?.on();
  /** The next ask that decides something, after the one the keys are on. */
  const nextAsk = () => {
    const r = now.current.rows.filter((i) => decides(i) && !forTeammate(i, me) && !now.current.receipts.has(i.id));
    const i = r.findIndex((x) => x.id === now.current.selected);
    pick(r[(i + 1) % Math.max(1, r.length)]);
  };
  const keys: Binding[] = [
    { ...control("needs-down"), when: () => !under(), run: () => step(1) },
    // From the top of what's under the list, back up to its last row.
    { ...control("needs-up"), when: () => !under() || now.current.below!.atTop(), run: () => (under() ? pick(now.current.rows.at(-1)) : step(-1)) },
    {
      ...control("needs-expand"),
      when: () => !!now.current.selected,
      run: () => setOpen((o) => (o === now.current.selected ? null : now.current.selected)),
    },
    { ...control("needs-yes"), when: () => !!answerable(), run: () => press(0) },
    { ...control("needs-no"), when: () => !!answerable(), run: () => press(1) },
    { ...control("needs-done"), when: () => find(now.current.selected)?.kind === "todo" && !!answerable(), run: () => press(0) },
    { ...control("needs-next"), run: nextAsk },
    // The canvas's `n`, as a work section's (P9).
    ...(below ? [{ ...control("work.need"), chip: "next ask", run: nextAsk }] : []),
    {
      ...control("needs-open"),
      ...(goes ? {} : { chip: undefined }),
      // Not from a button of its own (Copy, an answer), which Enter presses.
      when: () => {
        const a = document.activeElement;
        return !!now.current.selected && (!a || a === document.body || !!a.closest("[data-need-item] > .k-row-line"));
      },
      run: () => {
        const i = find(now.current.selected);
        if (i) goTo(i);
      },
    },
  ];
  // Bound where the list is the page's own (the Overview, the Inbox); a board's `j` `k` are its tiles'.
  useBindings(keyed ? keys : [], []);

  // Each board with an ask not read yet, read once.
  useEffect(() => {
    const unread = now.current.rows.filter((i) => i.kind === "board_ask" && i.subject.board && !reading.current.has(i.id));
    for (const b of new Set(unread.map((i) => i.subject.board!))) {
      for (const i of unread) if (i.subject.board === b) reading.current.add(i.id);
      boards.get(b).then(
        (v) => {
          setAsked((m) => new Map([...m, ...v.zones.flatMap((z) => z.rows.flatMap((r) => (r.ask ? [[r.ask.id, r] as const] : [])))]));
          setBoardTitles((m) => new Map(m).set(b, v.board.title));
        },
        () => {},
      );
    }
  });

  /** One item's row. `extra` replaces what it offers besides its answers. */
  const row = (i: InboxItem, extra?: (i: InboxItem, answers: boolean) => ComponentChildren) => {
    const done = receipts.get(i.id);
    // A board's ask as its board draws it: its why, and the option it recommends; a teammate's answered here only where its board says you may.
    const r = asked.get(i.id);
    // A pane's ask of yours that this page only watches says why, and offers nothing that would be refused (Arugula #1860).
    const asker = !done && fleet && decides(i) && !forTeammate(i, me) ? paneOfItem(fleet, i) : undefined;
    const held = asker ? heldWhy(fleet!, asker) : null;
    // A guided session's card answers from its own body: its rows, then File (Arugula #2243).
    const guided = !done && i.guided ? i.guided : null;
    const a = done || held || guided || (i.kind === "board_ask" && forTeammate(i, me) && !r?.ask?.can_answer) ? null : answering(fleet, i);
    // A form, or several questions, that no option answers: the pane's own form, in the row, where it's yours to steer.
    const p = !done && !a && !held && fleet ? paneOfItem(fleet, i) : undefined;
    const form = p && yours(fleet!, p) && (p.info.ask as Ask | null | undefined)?.kind !== "permission" ? ((p.info.ask as Ask | null | undefined) ?? null) : null;
    const said = needOf(i, me, fleet, a);
    // The page's own reference for it, where it knows one (a board's `#issue`).
    const ref = refOf?.(i);
    const base: Need = ref ? { ...said, subject: { kind: said.subject?.kind ?? i.subject.type, id: ref, url: said.subject?.url } } : said;
    const ask = r?.ask && askNeed(r.ask, r.live?.number, Date.now());
    // Who it's from: a board ask's board and the agent that asked, else the item's sender.
    const source = r?.ask ? [boardTitles.get(i.subject.board ?? ""), r.ask.asked_by].filter(Boolean).join(" · ") : i.from.name;
    const drawn = ask ? { ...base, subject: ask.subject ?? base.subject, lines: ask.lines, why: ask.why, answer: a ? ask.answer : undefined, source } : { ...base, source };
    // What waits in a tab here says which one (Lift 9).
    const tab = tabOf?.(i);
    // A guided session's card says its summary and rows in its body, and
    // answers there: no lines above it, and no kind's default answers.
    const need = guided ? { ...drawn, kind: "findings", lines: [], why: undefined } : tab ? { ...drawn, kind: tab.word ?? `tab ${tab.n}` } : drawn;
    const from = i.from.name ?? i.from.agent;
    const review = !tab && reviews(i) && api.openForge;
    return (
      <NeedRow
        key={i.id}
        item={i.id}
        need={need}
        mark={markOf(i)}
        meta={decides(i) || done || need.for ? undefined : [from ?? ""].filter(Boolean)}
        open={open === i.id}
        selected={selected === i.id}
        receipt={done?.receipt}
        onToggle={() => {
          setOpen(open === i.id ? null : i.id);
          setSelected(i.id);
          peek?.(i);
        }}
        onAnswer={a ? (o, note) => void answer(i, a, o, note) : undefined}
        held={held ?? undefined}
        ask={form ?? undefined}
        actions={form && p ? { answer: (content) => void answerForm(i, p, form, "answer", content), decline: () => void answerForm(i, p, form, "deny") } : undefined}
        keyed={keyed}
        data-inbox-item={i.id}
        children={guided ? <GuidedCardBody c={guided} state="open" mine={!forTeammate(i, me)} dismiss={!!i.answer?.options.includes("Dismiss")} answer={(choice, file) => fileGuided(i, choice, file)} /> : undefined}
        data-inbox-kind={i.kind}
        extra={
          guided ? undefined : extra ? (
            extra(i, !!a)
          ) : review ? (
            // Arugula #1789: a PR to review, reviewed here; GitHub's page beside it.
            <Button keys={keyed ? "↵" : undefined} onClick={() => goTo(i)} data-need-review={i.id}>
              Review
            </Button>
          ) : undefined
        }
        go={
          guided || extra ? undefined : review ? (
            <a class="link" href={i.subject.url} target="_blank" rel="noopener" data-need-github={i.id}>
              On GitHub <ChevronIcon dir="right" />
            </a>
          ) : tab || opens(i) ? (
            // Where it leads, not an answer (Arugula #2226): a link apart from them.
            <button type="button" class="link" aria-keyshortcuts={keyed ? "↵" : undefined} onClick={() => goTo(i)} data-need-open>
              {tab ? "Open its tab" : goWords(i)} <ChevronIcon dir="right" />
            </button>
          ) : undefined
        }
      />
    );
  };

  return {
    receipts,
    busy,
    /** Open a row and bring it into view, as a link to it does. */
    show: (id: string) => {
      setSelected(id);
      setOpen(id);
      requestAnimationFrame(() => document.querySelector(`[data-need-item="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "center" }));
    },
    kept,
    row,
    dismiss,
    /** The row the keys are on, and the one open (the Inbox's list beside them, Arugula #2467). */
    selected,
    opened: open,
    /** The rows the keys move through, in the order they're drawn. */
    order: (rows: InboxItem[]) => void (now.current.rows = rows),
    /** Open an item where it lives: a PR to review, here (Arugula #1789). */
    open: (i: InboxItem) => openItem(i, api, here),
  };
}
