// A call's summary in its thread (Arugula #1923): the `summary` message the
// machine that transcribed the call's end posts once everyone has left,
// drawn from its `summary` in place of its Markdown. What was decided and
// what's still open, as lists; what someone said should be done, as a row
// each, with "Make this issue in Arugula" (or, in an issue's thread, "Make
// this ask", whom to ask filled in from the call; a to-do, Arugula #2133,
// "Add to my to-dos" for its person alone) and "Dismiss". One the
// reader can't make (no project to file in, no row to ask on, or no right
// to write there: control says, Arugula #2067) is plain text, with no
// buttons. A click writes as
// whoever clicks, with their rights, through
// `POST /api/chat/rooms/:room/summaries/:seq/proposals/:id`; then it's a
// dim receipt for everyone ("Made by Ada now · #123"). Nothing is made by
// itself. One done while the call ran, or found already there on a click,
// says so instead ("Filed as #2058", Arugula #2060; "Already tracked:
// #224" for one tracked apart from the call, #2127, or "Already tracked:
// #2099, #2108, #2110", a link each, for work several cover, #2248; "Done in this room"
// for one an agent's post said it did while the call ran, #2150, with a
// quiet "Make anyway", since that mark is the model's judgment), with
// its link and no
// buttons; an open question answered during the call, or asked on a row,
// links that, and a decision where it's recorded. "Read the transcript"
// jumps to the call's first transcript post, in its call's thread
// (Arugula #2219). On a call's item it's drawn inside the item's card.

import { useState } from "preact/hooks";
import { platformFetch, refusalOf } from "../maintenance";
import { usePlatformApi } from "../platform-api";
import type { CallMade, CallProject, CallProposal, ChatCallSummary, ChatMessage, ChatRoom } from "../proto";
import { Surface } from "../kit/surface";
import { Row } from "../kit/row";
import { Button } from "../kit/button";
import { TextField } from "../kit/field";
import { receiptLine } from "../kit/need-row";
import { Time } from "../ui/time";
import { chat } from "../chat-store";
import { alreadyItems, alreadyLine, alreadyWords, byPost, makeLabel, makes, pointLinkWords, proposalMeta, summaryHeading, todoReceipt } from "./call-summary-words";

/** A made or dismissed proposal's receipt, from where the reader stands. */
export function proposalReceipt(p: CallProposal, me: (account: string) => boolean): string | null {
  const d = p.done;
  if (!d) return null;
  const already = alreadyLine(p);
  if (already) return already;
  const todo = todoReceipt(p, me(d.by));
  if (todo) return todo;
  const by = me(d.by) ? "you" : d.name || "someone";
  return receiptLine({ what: d.made ? "Made" : "Dismissed", by, at: "", note: d.made ? d.item ?? undefined : undefined });
}

const path = (room: string, seq: number, id: string) =>
  `/api/chat/rooms/${encodeURIComponent(room)}/summaries/${seq}/proposals/${encodeURIComponent(id)}`;

/** One proposal: its title and who proposed it, and, while nobody has
 * made or dismissed it, its buttons. */
function Proposal({ room, seq, p: given, filesIn }: { room: ChatRoom; seq: number; p: CallProposal; filesIn?: CallProject }) {
  const nav = usePlatformApi().nav;
  const [p, setP] = useState(given);
  const [who, setWho] = useState(given.who ?? "");
  const [busy, setBusy] = useState<"make" | "dismiss" | null>(null);
  const [error, setError] = useState<string | null>(null);
  // The room's newer word (someone else clicked) wins over what this click
  // left; a post's mark (Arugula #2150) gives way to this click's Make anyway.
  const now = given.done && !(byPost(given.done) && p.done && !byPost(p.done)) ? given : p;
  const act = async (make: boolean) => {
    setBusy(make ? "make" : "dismiss");
    setError(null);
    try {
      const body = make && now.kind === "ask" ? { make, who: who.trim() } : { make };
      const res = await platformFetch(path(room.id, seq, now.id), {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
        credentials: "same-origin",
      });
      const j = (await res.json().catch(() => ({}))) as CallProposal & { error?: string };
      if (!res.ok) throw new Error(refusalOf(res.status, j, `HTTP ${res.status}`));
      setP(j);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(null);
    }
  };
  const receipt = proposalReceipt(now, (a) => a === chat.me);
  const meta = [proposalMeta(now), ...(now.said_by ? [`said by ${now.said_by}`] : [])];
  // Work several items cover between them (Arugula #2248): a link to each.
  const several = alreadyItems(now);
  const linked =
    several.length > 1 ? (
      <span data-proposal-already>
        {alreadyWords(now)}
        {several.map((l, i) => (
          <>
            {i > 0 && ", "}
            {l.url ? <a href={l.url}>{l.item}</a> : l.item}
          </>
        ))}
      </span>
    ) : (
      receipt
    );
  if (receipt) {
    // Where it was done: its issue or ask, or the post in this room that did it (Arugula #2150).
    const d = now.done;
    const href = d?.made ? (d.url ?? (d.already && d.seq != null ? nav.roomLink(room.id, d.seq) : null)) : null;
    // A post's mark is the model's judgment: a quiet Make anyway, where they may make it.
    const anyway = byPost(d) && makes(now, room);
    return (
      <Row
        kind="done"
        mark="done"
        title={href ? <a href={href}>{now.title}</a> : now.title}
        meta={[...meta, linked]}
        open={anyway || undefined}
        data-proposal={now.id}
        data-proposal-done={now.done?.already ? "already" : now.done?.made ? "made" : "dismissed"}
      >
        {anyway && (
          <>
            {now.kind === "ask" && <TextField label="Ask whom" value={who} onInput={setWho} placeholder="A member of the project" data-proposal-who />}
            {error && (
              <p class="bad" role="alert">
                {error}
              </p>
            )}
            <div class="k-row-actions">
              <Button class="dim" disabled={busy !== null || (now.kind === "ask" && !who.trim())} onClick={() => act(true)} data-proposal-make-anyway>
                {busy === "make" ? "Making…" : "Make anyway"}
              </Button>
            </div>
          </>
        )}
      </Row>
    );
  }
  // Nowhere to make it, or not theirs to make (Arugula #2067): plain text,
  // never a button that can only fail.
  if (!makes(now, room)) {
    return (
      <Row kind="plain" title={now.title} meta={meta} open data-proposal={now.id} data-proposal-kind={now.kind} data-proposal-plain>
        {now.body && <p class="dim">{now.body}</p>}
      </Row>
    );
  }
  return (
    <Row kind="need" mark="waits" title={now.title} meta={meta} open data-proposal={now.id} data-proposal-kind={now.kind}>
      {now.body && <p class="dim">{now.body}</p>}
      {now.kind === "ask" && <TextField label="Ask whom" value={who} onInput={setWho} placeholder="A member of the project" data-proposal-who />}
      {error && (
        <p class="bad" role="alert">
          {error}
        </p>
      )}
      <div class="k-row-actions">
        <Button kind="primary" disabled={busy !== null || (now.kind === "ask" && !who.trim())} onClick={() => act(true)} data-proposal-make>
          {busy === "make" ? "Making…" : makeLabel(now, filesIn)}
        </Button>
        <Button disabled={busy !== null} onClick={() => act(false)} data-proposal-dismiss>
          {busy === "dismiss" ? "Dismissing…" : "Dismiss"}
        </Button>
      </div>
    </Row>
  );
}

/** A `summary` message's body, in place of its Markdown. */
export function CallSummaryBody({
  room,
  m,
  s,
  seq = m.seq,
  thread = m.parent,
  inside = false,
}: {
  room: ChatRoom;
  m: ChatMessage;
  s: ChatCallSummary;
  /** The summary's own post, when it's drawn on its call's item
   * (Arugula #2219): its proposals are made through it. */
  seq?: number;
  /** The call's thread, where its transcript is (Arugula #2219). */
  thread?: number;
  /** Drawn inside the call's item, which is the card and says how long
   * it ran and who was on it. */
  inside?: boolean;
}) {
  const nav = usePlatformApi().nav;
  // What answered an open question during the call, the ask it's already
  // asked on, or where a decision is recorded (Arugula #2127): an issue or
  // an ask by its link, a post in this room by its place.
  const answered = (a: CallMade, key: "decided" | "questions") => {
    const href = a.url ?? (a.seq != null ? nav.roomLink(room.id, a.seq) : null);
    const words = a.item ?? "in this room";
    return (
      <span class="dim" data-summary-answered>
        {` · ${pointLinkWords(key, a)}`}
        {href ? <a href={href}>{words}</a> : words}
      </span>
    );
  };
  const points = (title: string, ps: ChatCallSummary["decisions"], key: "decided" | "questions") =>
    ps.length > 0 && (
      <section data-summary-section={key}>
        <strong>{title}</strong>
        <ul>
          {ps.map((p, i) => (
            <li key={i}>
              {p.text}
              {p.answered && answered(p.answered, key)}
            </li>
          ))}
        </ul>
      </section>
    );
  const body = (
    <>
      {/* On its call's item, the item's line says it (Arugula #2219). */}
      {!inside && (
        <p>
          <strong data-summary-heading>{summaryHeading(s)}</strong> · <Time at={s.ended_at} />
        </p>
      )}
      {points("Decided", s.decisions, "decided")}
      {points("Open questions", s.questions, "questions")}
      {s.decisions.length + s.questions.length + s.proposals.length === 0 && <p class="dim">Nothing was decided or left open.</p>}
      {s.proposals.length > 0 && (
        <section data-summary-section="proposed">
          <strong>Proposed</strong>
          {s.proposals.map((p) => (
            <Proposal key={`${p.id}:${p.done?.at ?? 0}`} room={room} seq={seq} p={p} filesIn={s.files_in} />
          ))}
        </section>
      )}
      {s.from > 0 && (
        <p>
          <a
            href={nav.roomLink(room.id, s.from, thread)}
            data-summary-transcript={s.from}
            onClick={(e) => {
              e.preventDefault();
              // In its call's thread (Arugula #2219); a call from before
              // items has it in the room.
              nav.openRoom(room.id, s.from, thread);
            }}
          >
            Read the transcript
          </a>
        </p>
      )}
    </>
  );
  return inside ? (
    <section data-call-summary={seq} aria-label="Call summary">
      {body}
    </section>
  ) : (
    <Surface kind="card" as="article" data-call-summary={seq} aria-label="Call summary">
      {body}
    </Surface>
  );
}
