// A call's summary in its thread (Arugula #1923): the `summary` message the
// machine that transcribed the call's end posts once everyone has left,
// drawn from its `summary` in place of its Markdown. What was decided and
// what's still open, as lists; what someone said should be done, as a row
// each, with "Make this issue" (or, in an issue's thread, "Make this ask",
// whom to ask filled in from the call) and "Dismiss". A click writes as
// whoever clicks, with their rights, through
// `POST /api/chat/rooms/:room/summaries/:seq/proposals/:id`; then it's a
// dim receipt for everyone ("Made by Ada now · #123"). Nothing is made by
// itself. "Read the transcript" jumps to the call's first transcript post.

import { useState } from "preact/hooks";
import { platformFetch, refusalOf } from "../maintenance";
import { usePlatformApi } from "../platform-api";
import type { CallProposal, ChatCallSummary, ChatMessage, ChatRoom } from "../proto";
import { Surface } from "../kit/surface";
import { Row } from "../kit/row";
import { Button } from "../kit/button";
import { TextField } from "../kit/field";
import { receiptLine } from "../kit/need-row";
import { Time } from "../ui/time";
import { chat } from "../chat-store";
import { makeLabel, summaryHeading } from "./call-summary-words";

/** A made or dismissed proposal's receipt, from where the reader stands. */
export function proposalReceipt(p: CallProposal, me: (account: string) => boolean): string | null {
  const d = p.done;
  if (!d) return null;
  const by = me(d.by) ? "you" : d.name || "someone";
  return receiptLine({ what: d.made ? "Made" : "Dismissed", by, at: "", note: d.made ? d.item ?? undefined : undefined });
}

const path = (room: string, seq: number, id: string) =>
  `/api/chat/rooms/${encodeURIComponent(room)}/summaries/${seq}/proposals/${encodeURIComponent(id)}`;

/** One proposal: its title and who proposed it, and, while nobody has
 * made or dismissed it, its buttons. */
function Proposal({ room, seq, p: given }: { room: ChatRoom; seq: number; p: CallProposal }) {
  const [p, setP] = useState(given);
  const [who, setWho] = useState(given.who ?? "");
  const [busy, setBusy] = useState<"make" | "dismiss" | null>(null);
  const [error, setError] = useState<string | null>(null);
  // The room's newer word (someone else clicked) wins over what this click left.
  const now = given.done ? given : p;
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
  // An ask goes on the row of the issue whose thread this is: elsewhere it
  // can only be dismissed.
  const asks = room.kind === "object" && !!room.target?.startsWith("iss_");
  const makes = now.kind !== "ask" || asks;
  const meta = [now.kind === "ask" ? (now.who ? `ask ${now.who}` : "ask") : "issue", ...(now.said_by ? [`said by ${now.said_by}`] : [])];
  if (receipt) {
    return (
      <Row
        kind="done"
        mark="done"
        title={now.done?.made && now.done.url ? <a href={now.done.url}>{now.title}</a> : now.title}
        meta={[...meta, receipt]}
        data-proposal={now.id}
        data-proposal-done={now.done?.made ? "made" : "dismissed"}
      />
    );
  }
  return (
    <Row kind="need" mark="waits" title={now.title} meta={meta} open data-proposal={now.id} data-proposal-kind={now.kind}>
      {now.body && <p class="dim">{now.body}</p>}
      {now.kind === "ask" && !asks && <p class="dim">An ask goes on an issue's board row: this room isn't an issue's thread.</p>}
      {now.kind === "ask" && asks && <TextField label="Ask whom" value={who} onInput={setWho} placeholder="A member of the project" data-proposal-who />}
      {error && (
        <p class="bad" role="alert">
          {error}
        </p>
      )}
      <div class="k-row-actions">
        {makes && (
          <Button kind="primary" disabled={busy !== null || (now.kind === "ask" && !who.trim())} onClick={() => act(true)} data-proposal-make>
            {busy === "make" ? "Making…" : makeLabel(now)}
          </Button>
        )}
        <Button disabled={busy !== null} onClick={() => act(false)} data-proposal-dismiss>
          {busy === "dismiss" ? "Dismissing…" : "Dismiss"}
        </Button>
      </div>
    </Row>
  );
}

/** A `summary` message's body, in place of its Markdown. */
export function CallSummaryBody({ room, m, s }: { room: ChatRoom; m: ChatMessage; s: ChatCallSummary }) {
  const nav = usePlatformApi().nav;
  const points = (title: string, ps: ChatCallSummary["decisions"], key: string) =>
    ps.length > 0 && (
      <section data-summary-section={key}>
        <strong>{title}</strong>
        <ul>
          {ps.map((p, i) => (
            <li key={i}>{p.text}</li>
          ))}
        </ul>
      </section>
    );
  return (
    <Surface kind="card" as="article" data-call-summary={m.seq} aria-label="Call summary">
      <p>
        <strong data-summary-heading>{summaryHeading(s)}</strong> · <Time at={s.ended_at} />
      </p>
      {points("Decided", s.decisions, "decided")}
      {points("Open questions", s.questions, "questions")}
      {s.decisions.length + s.questions.length + s.proposals.length === 0 && <p class="dim">Nothing was decided or left open.</p>}
      {s.proposals.length > 0 && (
        <section data-summary-section="proposed">
          <strong>Proposed</strong>
          {s.proposals.map((p) => (
            <Proposal key={`${p.id}:${p.done?.at ?? 0}`} room={room} seq={m.seq} p={p} />
          ))}
        </section>
      )}
      {s.from > 0 && (
        <p>
          <a
            href={nav.roomLink(room.id, s.from)}
            data-summary-transcript={s.from}
            onClick={(e) => {
              e.preventDefault();
              nav.openRoom(room.id, s.from);
            }}
          >
            Read the transcript
          </a>
        </p>
      )}
    </Surface>
  );
}
