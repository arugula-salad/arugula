// Asks (Arugula #214): what a thread's agent session still needs from its
// asker, as a form where it was posted, in the thread and, sent there too,
// the channel. Its message is the platform's (no author, `via` `ask:repo`
// or `ask:<ses>`) and mentions its asker while it's open, so it's their
// unread mention and was pushed to them once; answered, it mentions nobody
// and draws as a line.
//
// - `ask:repo`: which repo `@arugula` works in, when the project's
//   workspaces have several and the ask named none. One button each
//   (`GET`/`POST /api/chat/rooms/:room/asks/:seq`), for its asker only;
//   the session starts on the best box with that repo, and its card comes
//   into the thread.
// - `ask:<ses>`: what the session's agent asks while it's `needs_input`:
//   the session's card's own form (`SessionAskForm`, `./session-card`), a
//   button per choice, and the agent's question in words where it takes
//   them. Its project's owners and editors answer it, as on the card.
//   Answered there, its text gains a line, "<name> answered: <choice>"
//   (Arugula #215), drawn after the question.
// - `ask:<prp>`: what an agent session (the chief of staff) proposes to do
//   as its person (Arugula #1278): start an agent on an issue, stop
//   sessions, lead a board (`run_board`, Arugula #1416: the board, where
//   its lead runs, which machines its issue agents may use and how many at
//   once, and when the grant lapses), or dismiss asks; or a to-do (`todo`,
//   Arugula #1462). Its card (`ProposalCard`) is the row Needs you draws
//   for it (Arugula #2192, a `NeedCard`): who it's from, what, the why in
//   its panel, a to-do's how in a well to copy, and its answers, Approve
//   and Deny, or Done and Can't with a note checked for secrets (a to-do
//   answered through the Inbox, `POST /api/inbox/{prp}`), for that person
//   only; what each action names (its issue, prompt, sessions, board) is
//   under them. The Overview's staff tab adds Open, to the room it was
//   asked in. It's one record with the row: answered either place, the
//   card reads it again and is one dim line saying what answering did; a
//   to-do's, the receipt the row shows ("Done by you 3:41 PM · <note>"),
//   whose note is its person's alone.
// - `ask:<ask>`: a board's ask, posted with its link (Arugula #2192): its
//   link's card alone (`BoardAskMessage`, `./previews`), with no message
//   around it; until the card is read, or for a reader who can't see the
//   ask, the message's text.
// - `ask-taken:<ask>`: words its person typed in the board ask's thread,
//   held a minute as their answer (`AskTakenLine`): the platform's reply,
//   "Taken as your answer: …", drawn as a system line with Undo
//   (`POST …/asks/:seq/undo`, the line's seq). Undo shows to every reader:
//   the line's thread parent is the ask, whose card alone knows `mine`,
//   and control refuses anyone but the person who replied (403), which the
//   line then says. Sent, undone or overtaken, control rewrites the line
//   (`via` `system`) and its `Changed` event redraws it as a plain line.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { platformFetch, refusalOf } from "../maintenance";
import { usePlatformApi } from "../platform-api";
import type { ChatAsk, ChatMessage, ChatRoom, ProposalRun, SessionAct, SessionView } from "../proto";
import { Bar, BarWhere } from "../ui/bar";
import { StateChip } from "../ui/state-chip";
import { Card } from "../ui/card";
import { ChevronIcon } from "../ui/icons";
import { receiptLine, type Receipt } from "../kit/need-row";
import { ChatMarkdown } from "./chat-markdown";
import { askOfMessage, clock, proposalAction, proposalNeed } from "./ask-need";
import { NeedCard } from "./need-card";
import { BoardAskMessage } from "./previews";
import { ChoiceForm, SessionAskForm, useSession } from "./session-card";
import { GuidedCardBody } from "./guided-card";

export { askOfMessage, clock };

const enc = encodeURIComponent;

/** Where an ask is read and answered. */
const askPath = (room: string, seq: number) => `/api/chat/rooms/${enc(room)}/asks/${seq}`;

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

/** An ask's message, in place of its text. */
export function AskMessage({ room, m }: { room: ChatRoom; m: ChatMessage }) {
  const of = askOfMessage(m)!;
  return (
    <div class="thread-msg first session-msg" data-msg={m.seq}>
      <div class="msg-gutter" />
      <div class="msg-body">
        {of === "repo" ? <RepoAsk room={room} m={m} /> : of.startsWith("prp_") ? <ProposalAsk room={room} m={m} /> : of.startsWith("ask_") ? <BoardAskMessage room={room} m={m} ask={of} /> : <SessionAsk ses={of} m={m} />}
      </div>
    </div>
  );
}

/** A board ask's typed answer while it's held (`ask-taken:`): the
 * platform's line, with Undo until the minute's up. */
export function AskTakenLine({ room, m }: { room: ChatRoom; m: ChatMessage }) {
  const [busy, setBusy] = useState(false);
  const [undone, setUndone] = useState(false);
  const [said, setSaid] = useState<string | null>(null);
  const undo = async () => {
    setBusy(true);
    try {
      await call<{ undone: boolean }>("POST", `${askPath(room.id, m.seq)}/undo`);
      setUndone(true);
      setSaid(null);
    } catch (e) {
      setSaid((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class="msg-system" data-msg={m.seq} data-system data-ask-taken role="note">
      <span>{m.text}</span>
      {!undone && (
        <button type="button" class="link" disabled={busy} data-ask-taken-undo onClick={undo}>
          {busy ? "Undoing…" : "Undo"}
        </button>
      )}
      <time title={new Date(m.at).toLocaleString()}>{clock(m.at)}</time>
      {said && (
        <span class="bad" role="alert" data-ask-taken-said>
          {said}
        </span>
      )}
    </div>
  );
}

/** The ask's question without its typed fallback ("Reply with one: …"). */
function bare(text: string): string {
  return text.replace(/ Reply with one: .*$/s, "");
}

/** Which repo (`ask:repo`): its choices for its asker, and where it went. */
function RepoAsk({ room, m }: { room: ChatRoom; m: ChatMessage }) {
  const [a, setA] = useState<ChatAsk | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const path = askPath(room.id, m.seq);
  // Read again when it's answered (it stops mentioning anyone).
  useEffect(() => {
    let live = true;
    call<ChatAsk>("GET", path).then(
      (v) => live && setA(v),
      (e: Error) => live && setSaid(e.message),
    );
    return () => void (live = false);
  }, [path, m.mentions.length]);
  const answer = async (choice: string) => {
    setBusy(true);
    try {
      setA(await call<ChatAsk>("POST", path, { choice }));
      setSaid(null);
    } catch (e) {
      setSaid((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const open = a?.open ?? m.mentions.length > 0;
  if (!open) {
    return (
      <p class="session-ask-done dim" data-ask={m.seq} data-ask-state="answered">
        {bare(m.text)} <span>{a?.session ? "Answered." : "Asked again since."}</span>
      </p>
    );
  }
  const who = a?.asker_name || "its asker";
  return (
    <Card
      class="session-card session-ask"
      tone="warn"
      head={
        <Bar
          sub
          lead={
            <StateChip tone="warn" data-ask-label>
              {a?.mine ? "asks you" : `asks ${who}`}
            </StateChip>
          }
          where={<BarWhere>@arugula · which repo</BarWhere>}
        />
      }
      data-ask={m.seq}
      data-ask-state="open"
    >
      {a?.mine ? (
        <ChoiceForm question={bare(a.question)} choices={a.choices} words={false} busy={busy} answer={(c) => void answer(c)} />
      ) : (
        <>
          <p class="session-card-line session-ask-question">{bare(m.text)}</p>
          <p class="dim">{a ? `Waiting for ${who} to choose.` : "Reading it…"}</p>
        </>
      )}
      {said && (
        <p class="session-card-line bad" role="alert" data-ask-said>
          {said}
        </p>
      )}
    </Card>
  );
}

/** What a session's agent asks (`ask:<ses>`): its card's form, here too. */
function SessionAsk({ ses, m }: { ses: string; m: ChatMessage }) {
  const { view, set } = useSession(ses);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<string | null>(null);
  const c = view?.card;
  const open = m.mentions.length > 0 && !!c?.open && !c.answered;
  if (!view || !c || !open) {
    // Answered from its form or the card, its text says by whom and what
    // under the question (Arugula #215).
    const [question, ...answer] = m.text.split("\n");
    return (
      <p class="session-ask-done dim" data-ask={m.seq} data-ask-state={view && !open ? "answered" : "loading"}>
        {question}
        {answer.length > 0 ? (
          <span data-ask-answer> · {answer.join(" ")}</span>
        ) : (
          view && !open && <span> Answered.</span>
        )}
      </p>
    );
  }
  const act = async (a: SessionAct) => {
    setBusy(true);
    try {
      set(await call<SessionView>("POST", `/api/sessions/${enc(ses)}/actions`, a));
      setSaid(null);
    } catch (e) {
      setSaid((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const permission = c.open?.ask === "permission";
  return (
    <Card
      class="session-card session-ask"
      tone="warn"
      head={
        <Bar
          sub
          lead={
            <StateChip tone="warn" data-ask-label>
              {view.asked ? "asks you" : `asks ${c.asker_name || "its asker"}`}
            </StateChip>
          }
          where={
            <BarWhere>
              @arugula · {permission ? "permission" : "question"} · {ses.replace(/^ses_/, "").slice(0, 8)}
            </BarWhere>
          }
        />
      }
      data-ask={m.seq}
      data-ask-state="open"
      data-ask-session={ses}
    >
      <SessionAskForm c={c} may={view.may} busy={busy} act={(a) => void act(a)} />
      {said && (
        <p class="session-card-line bad" role="alert" data-ask-said>
          {said}
        </p>
      )}
    </Card>
  );
}

/** A proposal's message (`ask:<prp>`): its card, once it's read. */
function ProposalAsk({ room, m }: { room: ChatRoom; m: ChatMessage }) {
  const [a, setA] = useState<ChatAsk | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const path = askPath(room.id, m.seq);
  // Read again when it's answered elsewhere (it stops mentioning anyone).
  useEffect(() => {
    let live = true;
    call<ChatAsk>("GET", path).then(
      (v) => live && setA(v),
      (e: Error) => live && setSaid(e.message),
    );
    return () => void (live = false);
  }, [path, m.mentions.length]);
  if (!a?.proposal) {
    return (
      <p class="session-ask-done dim" data-ask={m.seq} data-ask-state="loading" data-proposal>
        {m.text}
        {said && (
          <span class="bad" data-ask-said>
            {" "}
            {said}
          </span>
        )}
      </p>
    );
  }
  return <ProposalCard a={a} project={room.project} answered={setA} />;
}

/** Machines whose remote input was off as a card was raised (Arugula
 * #1860): Approve would be refused there, so the card says so first, and
 * what turns it on. `then` says what that means for this card. */
function InputOff({ on, then }: { on: string[]; then?: string }) {
  if (!on.length) return null;
  return (
    <p class="session-card-line bad" data-proposal-input-off={on.join(" ")}>
      Remote input is off on <b>{on.join(", ")}</b>
      {then ? `: ${then}` : ""}; <code>arugulad sharing remote-input on</code> there turns it on
    </p>
  );
}

/** A "Lead this board" card's lines (Arugula #1416, #1829): the board, who
 * leads it and where (a running session, or a new one; the lead it
 * replaces), where its issue agents may and how many at once, and when the
 * grant lapses. With a repo, each machine's clone of it as the machine said
 * when the card was raised (Arugula #1458): a machine with none is said, as
 * is one that couldn't be asked. A machine whose remote input was off is
 * said too, with or without a repo (Arugula #1860), and that its issue
 * agents on Cloud workspaces open their PRs as the person (Arugula #1869). */
function RunLines({ run, project }: { run: ProposalRun; project: string | null }) {
  const board = project ? `/p/${enc(project)}/boards/${enc(run.board)}` : null;
  const repo = run.repo ?? null;
  const said = new Map((run.checkouts ?? []).map((c) => [c.machine, c.repo ?? null]));
  const off = new Set((run.checkouts ?? []).filter((c) => c.remote_input_off).map((c) => c.machine));
  const lead = run.lead_machine;
  const leadAt = repo && said.has(lead.id) ? said.get(lead.id) : undefined;
  const others = run.machines.filter((m) => m.id !== lead.id);
  const without = repo ? others.filter((m) => said.has(m.id) && !said.get(m.id)) : [];
  const unasked = repo ? run.machines.filter((m) => !said.has(m.id)) : [];
  const othersOff = others.filter((m) => off.has(m.id)).map((m) => m.name);
  return (
    <>
      <p class="session-card-line session-ask-question" data-proposal-board={run.board}>
        Lead {board ? <a href={board}>{run.board_title || run.board}</a> : <b>{run.board_title || run.board}</b>}
      </p>
      {run.session ? (
        <p class="session-card-line" data-proposal-lead={lead.id} data-proposal-lead-session>
          Lead: <b>{run.session}</b> on <b>{lead.name}</b>
        </p>
      ) : (
        <p class={`session-card-line${leadAt === null ? " bad" : ""}`} data-proposal-lead={lead.id}>
          Lead: a new session on <b>{lead.name}</b>
          {leadAt ? ` · in ${leadAt}` : leadAt === null ? ` · no clone of ${repo} there, so it won't start` : ""}
        </p>
      )}
      {off.has(lead.id) && <InputOff on={[lead.name]} />}
      {run.replaces && (
        <p class="session-card-line dim" data-proposal-replaces>
          Instead of {run.replaces}, whose schedules move over
        </p>
      )}
      <p class="session-card-line" data-proposal-machines>
        Issue agents on {run.machines.map((m) => m.name).join(", ")} · up to {run.cap} at once
      </p>
      {without.length > 0 && (
        <p class="session-card-line bad" data-proposal-no-clone>
          No clone of {repo} on {without.map((m) => m.name).join(", ")}: no issue agent starts there
        </p>
      )}
      <InputOff on={othersOff} then="no issue agent starts there" />
      {run.sends_prs && (
        <p class="session-card-line" data-proposal-sends-prs>
          Issue agents on Cloud workspaces open their PRs as you, through your machines
        </p>
      )}
      {unasked.length > 0 && (
        <p class="session-card-line" data-proposal-unasked>
          Couldn't ask {unasked.map((m) => m.name).join(", ")} for a clone of {repo}
        </p>
      )}
      <p class="session-card-line" data-proposal-lapse>
        {lapseWords(run.lapse_days)}
      </p>
    </>
  );
}

/** When a grant lapses, as its card says it. */
export function lapseWords(days: number | null | undefined): string {
  if (!days) return "Until the board closes";
  return days === 1 ? "For 1 day, or until the board closes" : `For ${days} days, or until the board closes`;
}

/** What answering a proposal did, in a line: who, and what came of it. */
/** A card its person dismissed on their chief of staff's Dismiss card
 * (Arugula #1745): "Dismissed by Aaron: answered in chat." */
function dismissedLine(a: ChatAsk): string | null {
  const o = a.proposal?.outcome;
  return a.proposal?.state === "cancelled" && o?.startsWith("dismissed by ") ? `D${o.slice(1)}.` : null;
}

export function answeredLine(a: ChatAsk): string {
  const p = a.proposal!;
  const who = p.answered_by_name || "Someone";
  const dismissed = dismissedLine(a);
  if (dismissed) return dismissed;
  if (p.state === "denied") return `${who} denied it.`;
  // Its agent took it back (withdrawn, or superseded by a newer card): nobody approved it.
  if (p.state === "cancelled" || p.state === "withdrawn" || p.state === "superseded") return "Its agent withdrew it.";
  if (p.state === "failed") return `${who} approved it, and it failed: ${p.outcome ?? "no reason given"}`;
  // A slow machine still making the board's lead (Arugula #1829).
  if (p.state === "approving") return `${who} approved it: making the board's lead…`;
  // A dismiss says what it did as the person (Arugula #1745): "Aaron dismissed 3 asks."
  if (p.action === "dismiss_asks") return `${who} ${p.outcome ?? "dismissed them"}.`;
  return `${who} approved: ${p.outcome ?? "done"}`;
}

/** An answered to-do's receipt from its record (#1462): Done or Can't, when,
 * and the note, which control sends its person alone (`a.mine`). */
export function todoReceipt(a: ChatAsk): Partial<Receipt> | null {
  const p = a.proposal;
  if (!p?.todo) return null;
  return {
    ...(p.state === "done" ? { what: "Done" } : p.state === "cant" ? { what: "Can't" } : {}),
    ...(p.todo.answered_at ? { at: clock(p.todo.answered_at) } : {}),
    ...(p.todo.note && a.mine ? { note: p.todo.note } : {}),
  };
}

/** What answering a to-do left, in a line: the row's receipt; cancelled, its agent's. */
function todoLine(a: ChatAsk): string {
  const p = a.proposal!;
  if (p.state === "cancelled") return dismissedLine(a) ?? "Its agent cancelled it.";
  const r = todoReceipt(a);
  return receiptLine({ what: r?.what ?? "Answered", by: a.mine ? "you" : p.answered_by_name || "someone", at: r?.at ?? "", note: r?.note });
}

/** A start's prompt (Arugula #1885): what its agent is told, as chat's
 * Markdown, in a box of about 12 lines that scrolls, with "Show all" while
 * there's more than shows. */
function ProposalPrompt({ text }: { text: string }) {
  const [all, setAll] = useState(false);
  const [long, setLong] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  // Capped, whether there's more than shows.
  useLayoutEffect(() => {
    const el = box.current;
    if (el && !all) setLong(el.scrollHeight > el.clientHeight + 1);
  });
  return (
    <div class="proposal-prompt" data-proposal-prompt data-capped={all ? undefined : ""}>
      <div ref={box} class="proposal-prompt-box" role="region" aria-label="Its prompt" tabIndex={long && !all ? 0 : undefined}>
        <ChatMarkdown text={text} />
      </div>
      {long || all ? (
        <button type="button" class="link" aria-expanded={all} data-proposal-prompt-all onClick={() => setAll(!all)}>
          {all ? "Show less" : "Show all"}
        </button>
      ) : null}
    </div>
  );
}

/** A guided session's card (Arugula #2243), in its person's staff room:
 * control's own, so it says the guided session, not who asked. */
function GuidedProposal({ a, answered }: { a: ChatAsk; answered?: (a: ChatAsk) => void }) {
  const p = a.proposal!;
  const open = p.state === "open" && a.open;
  const answer = async (choice: "Approve" | "Deny", guided?: unknown) => {
    const v = await call<ChatAsk>("POST", askPath(a.room, a.seq), guided ? { choice, guided } : { choice });
    answered?.(v);
  };
  return (
    <Card
      class="session-card session-ask proposal-card"
      tone={open ? "warn" : undefined}
      head={
        <Bar
          sub
          lead={
            open ? (
              <StateChip tone="warn" data-ask-label>
                {a.mine ? "asks you" : `asks ${a.asker_name || "its person"}`}
              </StateChip>
            ) : undefined
          }
          where={<BarWhere>Guided session · file its rows</BarWhere>}
        />
      }
      data-ask={a.seq}
      data-ask-state={open ? "open" : "answered"}
      data-proposal={p.id}
      data-proposal-action="guided_findings"
      data-proposal-state={p.state}
    >
      <GuidedCardBody c={p.guided!} state={open ? "open" : p.state} mine={a.mine} answer={answer} />
    </Card>
  );
}

/** A proposal (Arugula #1278) or a to-do (#1462) as its Needs you row
 * (Arugula #2192): what its agent wants done and why, with its answers for
 * its person (`a.mine`); anyone else's says whom it waits on. Answered,
 * one dim line, linking the session it started. `answered` hears the ask
 * as answering left it; `open`, where there is one, opens the room it was
 * asked in (the Overview's staff tab). */
export function ProposalCard({ a, project, answered, open }: { a: ChatAsk; project: string | null; answered?: (a: ChatAsk) => void; open?: () => void }) {
  const api = usePlatformApi();
  // The choice being sent, while it is.
  const [busy, setBusy] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const p = a.proposal!;
  const action = proposalAction(p);
  // A "Lead this board" that failed is its person's to try again (Arugula #1829).
  const retry = p.action === "run_board" && p.state === "failed" && a.mine;
  const again = async () => {
    setBusy("Approve");
    try {
      const v = await call<ChatAsk>("POST", askPath(a.room, a.seq), { choice: "Approve" });
      setSaid(null);
      answered?.(v);
    } catch (e) {
      setSaid((e as Error).message);
    } finally {
      setBusy(null);
    }
  };
  // A guided session's card (Arugula #2243): its summary and rows, open or answered.
  if (p.action === "guided_findings" && p.guided) return <GuidedProposal a={a} answered={answered} />;
  if (p.state !== "open" || !a.open) {
    // A machine's start is a block there (`%N`), with no page of its own.
    const started = p.started?.startsWith("ses_") && project ? api.sessionHref?.(project, p.started) : undefined;
    return (
      <p class="session-ask-done dim" data-ask={a.seq} data-ask-state="answered" data-proposal={p.id} data-proposal-action={action} data-proposal-state={p.state}>
        {action === "todo" ? todoLine(a) : answeredLine(a)}
        {started && (
          <>
            {" "}
            <a href={started} title="The session it started" data-proposal-started>
              Its session
            </a>
          </>
        )}
        {retry && (
          <>
            {" "}
            <button type="button" class="link" disabled={busy !== null} data-proposal-retry onClick={again}>
              {busy ? "Trying…" : "Try again"}
            </button>
          </>
        )}
        {said && <span class="bad"> {said}</span>}
      </p>
    );
  }
  const answer = async (choice: string, note = "") => {
    if (busy) return;
    setBusy(choice);
    try {
      if (action !== "todo") answered?.(await call<ChatAsk>("POST", askPath(a.room, a.seq), { choice }));
      else {
        // Through the Inbox, as the row answers it; a page without one, the card's own route.
        if (api.inbox) await api.inbox.answer(p.id, choice, note);
        else await call<ChatAsk>("POST", askPath(a.room, a.seq), note.trim() ? { choice, note: note.trim() } : { choice });
        answered?.(await call<ChatAsk>("GET", askPath(a.room, a.seq)));
      }
      setSaid(null);
    } catch (e) {
      setSaid(action === "todo" ? `Couldn't answer it: ${(e as Error).message}` : (e as Error).message);
    } finally {
      setBusy(null);
    }
  };
  const need = proposalNeed(a, busy);
  const asks = p.asks ?? [];
  const issue = p.issue;
  // A native issue's page, in its project where the page knows it.
  const issueHref = issue && (project ? `/p/${enc(project)}/issues/${enc(issue.id)}` : `/issues/${enc(issue.id)}`);
  return (
    <NeedCard
      need={need}
      label={need.title}
      onAnswer={a.mine ? (o, note) => void answer(o.id, note) : undefined}
      held={a.mine ? undefined : `Waiting for ${a.asker_name || "its person"}.`}
      go={
        open ? (
          <button type="button" class="link" title="Open the chief of staff's room" data-proposal-open onClick={open}>
            Open in chat <ChevronIcon dir="right" />
          </button>
        ) : undefined
      }
      data-ask={a.seq}
      data-ask-state="open"
      data-proposal={p.id}
      data-proposal-action={action}
    >
      {action === "run_board" && p.run ? (
        <RunLines run={p.run} project={project} />
      ) : action === "dismiss_asks" ? (
        <ul class="proposal-sessions" data-proposal-asks data-proposal-dismiss={asks.length}>
          {asks.map((x) => (
            <li key={x.id} data-proposal-ask={x.id}>
              {x.item} {x.question} <span class="dim">· {x.board}</span>
              {x.why && <span class="dim"> · {x.why}</span>}
            </li>
          ))}
        </ul>
      ) : action === "start" ? (
        <>
          {issue && (
            <p class="session-card-line session-ask-question" data-proposal-issue={issue.ident ?? issue.number}>
              {/* A Plane item (Arugula #1857) by its IDENT-N: no issue page here draws it. */}
              {issue.ident ? (
                <>
                  {issue.ident} {issue.title}
                </>
              ) : (
                <a href={issueHref!}>
                  #{issue.number} {issue.title}
                </a>
              )}
            </p>
          )}
          {p.repo && (
            <p class="session-card-line dim" data-proposal-repo>
              in <code>{p.repo}</code>
            </p>
          )}
          {p.prompt && <ProposalPrompt text={p.prompt} />}
        </>
      ) : action === "close" ? (
        <ul class="proposal-sessions" data-proposal-sessions>
          {p.sessions.map((s) => {
            const page = project ? api.sessionHref?.(project, s.id) : undefined;
            return (
              <li key={s.id} data-proposal-session={s.id}>
                {page ? <a href={page}>{s.title}</a> : s.title} <span class="dim">· {s.state}</span>
              </li>
            );
          })}
        </ul>
      ) : null}
      {p.remote_input_off && <InputOff on={[p.remote_input_off]} />}
      {said && (
        <p class="session-card-line bad" role="alert" data-ask-said>
          {said}
        </p>
      )}
    </NeedCard>
  );
}
