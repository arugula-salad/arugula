// A guided session on the call bar (Arugula #2241, the Guided sessions
// Doc's prototype): wherever the bar is (under a room's head, an issue's,
// a board's, the agent panel's, or the dock), a line with the session's
// step, one clock, Back and Next; and under it the pane: every step with
// its mark (skipped ones stay, and come back at the end), the current step
// big (what to do, what you should see, what's a snag, its time against
// its budget), Passed, Snag and Skip with a free-form note, the newest of
// the log, and End session. With a character on the call, Hold to note
// (or hold `n`): what you say while holding is a note on the step, logged
// by its talker with nothing said (Arugula #2257). Everyone on the call sees the same step: a
// move by anyone, a tap here or a talker's step word, reaches every page
// (./guided). Starting one is "Guided session…" in the bar: one of the project's
// Docs and its section, or the steps an earlier one left.

import { useEffect, useRef, useState } from "preact/hooks";
import { control } from "../controls";
import { projectDocs } from "../docs/store";
import { Button } from "../kit/button";
import { TextField } from "../kit/field";
import { os, useBinding } from "../keys";
import type { GuidedMove, GuidedSession } from "../proto";
import { useSubscribe } from "../ui/hooks";
import { usePlatformApi } from "../platform-api";
import { openMenu } from "../ui/menu";
import { chat } from "../chat-store";
import { ChatMarkdown } from "./chat-markdown";
import "./threads.css";
import { guidedOf, moveGuided, recordersOf, recordGuided, startGuided, subscribeGuided, watchGuided } from "./guided";
import { setNoting } from "./call";
import { openScreenSettings } from "../desktop";
import { recordThisMac, ScreenFailed, thisMac } from "./guided-screen";
import { atEnd, budgetWords, cardWords, clockOf, clockWords, entryWords, onStepFor, placeOf, plainWords, saidBy, shownLog, STATE_MARK, stillToRun, tallyWords } from "./guided-words.ts";

/** How many of the log's newest lines the pane shows. */
const LOG_SHOWN = 5;

/** Whether the pane is open under the line, by room: it stays as the
 * person left it when the bar moves between its room and the dock. */
const opened = new Map<string, boolean>();

/** `room`'s guided session as the page knows it, watched while shown. */
function useGuided(room: string) {
  useEffect(() => watchGuided(room), [room]);
  useSubscribe(subscribeGuided);
  return guidedOf(room);
}

/** A clock that ticks while `on`. */
function useNow(on: boolean): number {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!on) return;
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [on]);
  return now;
}

/** "Guided session…" in the call bar's actions: start a guided session on the call,
 * from one of the project's Docs (a section with a checklist or a list of
 * questions), or the steps the last one left. Hidden while one runs. */
export function GuidedStartButton({ room, act }: { room: string; act: (run: () => Promise<void>) => void }) {
  const { session, loaded, supported } = useGuided(room);
  if (!loaded || !supported || (session && !session.ended_at)) return null;
  // Where its script may come from: the room's project, else (a team's
  // channel or DM) its team's projects.
  const r = chat.room(room);
  const projects = session?.project ? [session.project] : r?.project ? [r.project] : (r?.tag_projects ?? []);
  const left = session ? stillToRun(session).length : 0;
  if (!projects.length && !left) return null;
  return (
    <Button
      aria-haspopup="menu"
      title="Run a checklist or an interview guide on this call, step by step, for everyone on it"
      data-guided-start={room}
      onClick={(e) => {
        const from = e.currentTarget as HTMLElement;
        const at = from.getBoundingClientRect();
        const where = { clientX: at.left, clientY: at.bottom + 4, preventDefault: () => e.preventDefault() };
        const again =
          session && left
            ? [
                {
                  label: `The ${left} ${left === 1 ? "step" : "steps"} left of “${session.title}”`,
                  run: () => act(() => startGuided(room, { continues: session.id, runner: session.runner, findings: session.findings })),
                  attrs: { "data-guided-continue": session.id },
                },
              ]
            : [];
        if (!projects.length) return void openMenu(where, [{ header: "Start a guided session" }, ...again], { from, label: "Start a guided session" });
        act(async () => {
          const docs = (await Promise.all(projects.map((p) => projectDocs.list(p)))).flatMap((l) => l.docs);
          openMenu(
            where,
            [
              { header: "Start a guided session", note: "Pick a Doc, then its section with the steps" },
              ...again,
              ...(again.length && docs.length ? ["separator" as const] : []),
              ...docs.map((d) => ({ label: d.title, run: () => pickSection(where, from, room, d.project, d.id), attrs: { "data-guided-doc": d.id } })),
              ...(docs.length ? [] : [{ label: "This project has no Docs yet", run: () => {}, disabled: true }]),
            ],
            { from, label: "Start a guided session" },
          );
        });
      }}
    >
      Guided session…
    </Button>
  );

  function pickSection(where: Parameters<typeof openMenu>[0], from: HTMLElement, room: string, project: string, doc: string) {
    act(async () => {
      const v = await projectDocs.get(project, doc);
      openMenu(
        where,
        [
          { header: v.doc.title, name: true, note: "The section whose checklist or questions are the steps" },
          ...v.sections.map((s) => ({ label: s.heading || s.id, run: () => act(() => startGuided(room, { doc, project, section: s.id, title: `${v.doc.title} · ${s.heading || s.id}`, runner: { kind: "chief_of_staff", name: "" }, findings: {} })), attrs: { "data-guided-section": s.id } })),
        ],
        { from, label: v.doc.title },
      );
    });
  }
}

/** The call bar's guided session: its line, and the pane under it. Shows
 * the running one, or one that ended while this page watched it. `note`:
 * whether you hold the note key, or null when there's no talker to log
 * what's said (no character on the call, or the transcript paused). */
export function CallGuided({ room, docked, on, note = null }: { room: string; docked: boolean; on: boolean; note?: boolean | null }) {
  const { session, error } = useGuided(room);
  const [seen, setSeen] = useState<string | null>(null);
  const running = !!session && !session.ended_at;
  useEffect(() => {
    if (running) setSeen(session.id);
  }, [running, session?.id]);
  if (!session) return null;
  if (!running) return seen === session.id ? <GuidedEnded room={room} s={session} close={() => setSeen(null)} /> : null;
  return <GuidedRunning room={room} s={session} docked={docked} on={on} noting={on ? note : null} error={error} />;
}

/** The note key's own key, as `key:n` names it: let go of, it's up. */
const NOTE_KEY = control("chat.guided-note").keys[os][0]?.replace(/^key:/, "");

/** Hold to note (Arugula #2257): down while `note` is offered, by the key
 * too; up when it's let go, the window loses focus, or it goes. */
function useNoteKey(offered: boolean) {
  useBinding(offered ? { ...control("chat.guided-note"), run: (e) => !e.repeat && void setNoting(true) } : null, [offered]);
  useEffect(() => {
    if (!offered) return;
    const up = (e: KeyboardEvent) => e.key.toLowerCase() === NOTE_KEY && void setNoting(false);
    const away = () => void setNoting(false);
    window.addEventListener("keyup", up, true);
    window.addEventListener("blur", away);
    return () => {
      window.removeEventListener("keyup", up, true);
      window.removeEventListener("blur", away);
      away();
    };
  }, [offered]);
}

function GuidedRunning({ room, s, docked, on, noting, error }: { room: string; s: GuidedSession; docked: boolean; on: boolean; noting: boolean | null; error: string }) {
  const now = useNow(true);
  const [open, setOpenState] = useState(opened.get(room) ?? !docked);
  const setOpen = (v: boolean) => (opened.set(room, v), setOpenState(v));
  const [note, setNoteState] = useState("");
  // What's typed now: Enter straight after typing runs before the render
  // that would give `log` the new words.
  const typed = useRef("");
  const setNote = (v: string) => ((typed.current = v), setNoteState(v));
  const [failed, setFailed] = useState("");
  /** The failure is macOS's Screen Recording, off for Arugula: the line
   * offers its settings (Arugula #2261). */
  const [screenOff, setScreenOff] = useState(false);
  const step = s.steps.find((x) => x.id === s.current);
  const place = placeOf(s);
  const move = (op: GuidedMove, then?: () => void) => {
    setFailed("");
    moveGuided(room, s.id, op).then(then, (e: Error) => setFailed(e.message));
  };
  const next = () => move({ op: "next", from: s.current });
  const back = () => move({ op: "back", from: s.current });
  // Sent, the note clears, unless more was typed while it went.
  const sent = (was: string) => () => typed.current === was && setNote("");
  const mark = (state: "passed" | "snagged" | "skipped") => {
    const was = typed.current;
    if (step) move({ op: "mark", step: step.id, state, text: was.trim() || undefined, next: state !== "snagged" }, sent(was));
  };
  const log = () => {
    const was = typed.current;
    if (step && was.trim()) move({ op: "log", step: step.id, kind: "note", text: was.trim() }, sent(was));
  };
  useBinding(on ? { ...control("chat.guided-next"), run: next } : null, [on, s.id, s.current]);
  useBinding(on ? { ...control("chat.guided-back"), run: back } : null, [on, s.id, s.current]);
  useNoteKey(noting !== null);
  const first = s.steps[0]?.id === s.current;
  const end = atEnd(s);
  const left = stillToRun(s);
  const budget = budgetWords(step, onStepFor(s, now));
  return (
    <section class="guided" aria-label={`Guided session: ${s.title}`} data-guided={s.id} data-guided-step={s.current ?? ""} data-guided-rev={s.rev}>
      <div class="guided-line">
        <strong class="guided-title">{s.title}</strong>
        {/* Open, the pane says where it is; the line says it only shut. */}
        <span class="guided-where" data-guided-where>
          {open ? null : step ? (
            <>
              <span class="m-meta">
                Step {place} of {s.steps.length} · <span class="m-id">{step.id}</span>
              </span>{" "}
              {plainWords(step.title)}
            </>
          ) : (
            <span class="m-meta">Past the last step</span>
          )}
        </span>
        <span class="guided-clock" role="timer" title="The session's clock: every note carries its time on it" data-guided-clock>
          {clockWords(clockOf(s, now))}
        </span>
        <span class="chat-call-actions">
          <Button keys="," disabled={!on || first} data-guided-back onClick={back}>
            Back
          </Button>
          <Button kind="primary" keys="." disabled={!on || !s.current} data-guided-next onClick={next}>
            Next
          </Button>
          {noting !== null && (
            <Button
              kind={noting ? "primary" : "plain"}
              keys={NOTE_KEY}
              aria-pressed={noting}
              title="While you hold it, what you say is a note on this step: logged, with nothing said back"
              data-guided-hold-note={noting ? "held" : "up"}
              onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), void setNoting(true))}
              onPointerUp={() => void setNoting(false)}
              onPointerLeave={() => noting && void setNoting(false)}
              onKeyDown={(e) => (e.key === " " || e.key === "Enter") && !e.repeat && (e.preventDefault(), void setNoting(true))}
              onKeyUp={(e) => (e.key === " " || e.key === "Enter") && (e.preventDefault(), void setNoting(false))}
              onBlur={() => noting && void setNoting(false)}
            >
              {noting ? "Noting…" : "Hold to note"}
            </Button>
          )}
          <GuidedRecord room={room} s={s} on={on} failed={(words, off = false) => (setFailed(words), setScreenOff(off))} />
          <Button aria-expanded={open} data-guided-toggle onClick={() => setOpen(!open)}>
            {open ? "Hide steps" : "Steps"}
          </Button>
        </span>
      </div>
      {(failed || error) && (
        <p class="chat-call-banner" role="alert" data-guided-failed>
          <span>{failed || error}</span>
          {failed && screenOff && <Button onClick={() => void openScreenSettings()}>Open Settings</Button>}
          {failed && <Button onClick={() => (setFailed(""), setScreenOff(false))}>OK</Button>}
        </p>
      )}
      {open && (
        <div class="guided-body">
          <ol class="guided-steps" aria-label="Steps">
            {s.steps.map((x) => {
              const m = STATE_MARK[x.state];
              const cur = x.id === s.current;
              return (
                <li key={x.id}>
                  <button
                    type="button"
                    class={`guided-step is-${x.state}${cur ? " is-current" : ""}`}
                    aria-current={cur ? "step" : undefined}
                    title={`${x.id}: ${plainWords(x.title)} (${m.word})`}
                    disabled={!on}
                    data-guided-go={x.id}
                    data-state={x.state}
                    onClick={() => !cur && move({ op: "go", step: x.id })}
                  >
                    <span class="guided-mark" aria-hidden="true">
                      {m.mark}
                    </span>
                    <span class="m-id">{x.id}</span>
                    <span class="guided-step-words">{plainWords(x.title)}</span>
                    <span class="guided-state m-meta">{m.word}</span>
                  </button>
                </li>
              );
            })}
          </ol>
          <div class="guided-now">
            {step && (
              <div data-guided-current={step.id}>
                <p class="m-meta">
                  Step {place} of {s.steps.length} · <span class="m-id">{step.id}</span>
                  {step.group ? ` · ${step.group}` : ""}
                  {step.state !== "open" ? ` · ${STATE_MARK[step.state].mark} ${STATE_MARK[step.state].word}` : ""}
                </p>
                <div class="guided-do" data-guided-do>
                  <ChatMarkdown text={step.title} />
                </div>
                {step.see && (
                  <div class="guided-see" data-guided-see>
                    <h4>You should see</h4>
                    <ChatMarkdown text={step.see} />
                  </div>
                )}
                {step.snag_if && (
                  <div class="guided-see" data-guided-snag-if>
                    <h4>Snag if</h4>
                    <ChatMarkdown text={step.snag_if} />
                  </div>
                )}
                <p class={`guided-budget m-meta${budget.over ? " is-over" : ""}`} data-guided-budget={budget.over ? "over" : "in"}>
                  {budget.words}
                </p>
                <TextField label="Note" value={note} onInput={setNote} onEnter={log} placeholder="What happened: goes with Passed or Snag" disabled={!on} data-guided-note />
                <span class="guided-acts">
                  <Button kind="primary" disabled={!on} data-guided-pass onClick={() => mark("passed")}>
                    Passed
                  </Button>
                  <Button disabled={!on} data-guided-snag onClick={() => mark("snagged")}>
                    Snag
                  </Button>
                  <Button disabled={!on} data-guided-skip onClick={() => mark("skipped")}>
                    Skip for now
                  </Button>
                  <Button disabled={!on || !note.trim()} data-guided-add-note onClick={log}>
                    Add note
                  </Button>
                </span>
              </div>
            )}
            {end && (
              <div class="guided-left" data-guided-left={left.length}>
                <h4>{left.length ? "Still to run" : "Every step has run"}</h4>
                {left.length ? (
                  <span class="guided-acts">
                    {left.map((x) => (
                      <Button key={x.id} disabled={!on || x.id === s.current} title={plainWords(x.title)} data-guided-again={x.id} onClick={() => move({ op: "go", step: x.id })}>
                        {STATE_MARK[x.state].mark} {x.id} · {x.state === "skipped" ? "skipped" : "not run"}
                      </Button>
                    ))}
                  </span>
                ) : (
                  <p class="m-meta">{tallyWords(s)}. End the session for its summary.</p>
                )}
              </div>
            )}
            <GuidedLog s={s} />
            <span class="guided-acts">
              <span class="m-meta" data-guided-tally>
                {tallyWords(s)}
              </span>
              <Button disabled={!on} data-guided-end onClick={() => move({ op: "end" })}>
                End session
              </Button>
            </span>
          </div>
        </div>
      )}
    </section>
  );
}

/** The machines whose names the page has seen, by id: a recording's. */
const machineNames = new Map<string, string>();

/** Its screen recording (Arugula #2244): "Record…" picks the Mac the
 * person records on with macOS's own recording, which then cuts a clip
 * and a still around each snag and note once the session ends; marked, a
 * dot says where. In the desktop app on one of those Macs, the first item
 * has the app record this Mac's screen itself (Arugula #2261,
 * guided-screen.ts), until the session ends. */
function GuidedRecord({ room, s, on, failed }: { room: string; s: GuidedSession; on: boolean; failed: (words: string, screenOff?: boolean) => void }) {
  const r = s.recording;
  if (r) {
    const where = machineNames.get(r.machine);
    return (
      <span class="m-meta" style={{ color: "var(--fail)", whiteSpace: "nowrap" }} title={`The screen is being recorded${where ? ` on ${where}` : ""}: each snag and note gets a clip of it when the session ends`} data-guided-recording={r.machine}>
        ● Recording{where ? ` on ${where}` : ""}
      </span>
    );
  }
  return (
    <Button
      aria-haspopup="menu"
      disabled={!on}
      title="Record the screen with the session: each snag and note gets a clip and a still of it"
      data-guided-record
      onClick={(e) => {
        const from = e.currentTarget as HTMLElement;
        const at = from.getBoundingClientRect();
        const where = { clientX: at.left, clientY: at.bottom + 4, preventDefault: () => e.preventDefault() };
        failed("");
        recordersOf(room, s.id)
          .then(async (machines) => ({ machines, mac: await thisMac(machines) }))
          .then(
            ({ machines, mac }) => {
              for (const m of machines) machineNames.set(m.id, m.name);
              openMenu(
                where,
                [
                  mac
                    ? { header: "Record the screen", note: "Arugula records this Mac's screen until the session ends, then cuts a clip and a still around each snag and note. Or record with ⌘⇧5, save it to Movies/Arugula, and pick that Mac below." }
                    : { header: "Record the screen", note: "Start macOS's screen recording (⌘⇧5) and save it to Movies/Arugula, then pick that Mac. When the session ends, it cuts a clip and a still around each snag and note." },
                  ...(mac
                    ? [
                        {
                          label: "Record this Mac's screen",
                          run: () => void recordThisMac(room, s.id, mac.id).catch((e: Error) => failed(e.message, e instanceof ScreenFailed && e.denied)),
                          attrs: { "data-guided-record-here": mac.id },
                        },
                      ]
                    : []),
                  ...machines.map((m) => ({
                    label: `I'm recording on ${m.name}`,
                    run: () => void recordGuided(room, s.id, m.id).catch((e: Error) => failed(e.message)),
                    attrs: { "data-guided-record-on": m.id },
                  })),
                  ...(machines.length ? [] : [{ label: "None of your machines can make clips now: update Arugula on your Mac", run: () => {}, disabled: true }]),
                ],
                { from, label: "Record the screen" },
              );
            },
            (e: Error) => failed(e.message),
          );
      }}
    >
      Record…
    </Button>
  );
}

/** The newest lines of the log, each at its time on the clock. */
function GuidedLog({ s }: { s: GuidedSession }) {
  const lines = shownLog(s.log, LOG_SHOWN);
  return (
    <ol class="guided-log" aria-live="polite" aria-label="Notes and marks" data-guided-log={s.log.length}>
      {lines.length ? (
        lines.map((e) => (
          <li key={e.seq} data-guided-entry={e.kind}>
            <span class="m-meta">{clockWords(e.at - s.started_at)}</span>
            {e.step && <span class="m-id">{e.step}</span>}
            <span>{entryWords(e)}</span>
            {saidBy(e) && <span class="m-meta">· {saidBy(e)}</span>}
          </li>
        ))
      ) : (
        <li class="m-meta">Notes and snags show here, each at its time on the clock.</li>
      )}
    </ol>
  );
}

/** A guided session that ended while this page watched it: its tally and
 * time, and the steps it left, to run again. */
function GuidedEnded({ room, s, close }: { room: string; s: GuidedSession; close: () => void }) {
  const left = stillToRun(s).length;
  const [failed, setFailed] = useState("");
  const nav = usePlatformApi().nav;
  // Its card (Arugula #2243): everyone reads how many rows wait; its person opens it.
  const card = s.card;
  const words = card && cardWords(card);
  return (
    <section class="guided" aria-label={`Guided session ended: ${s.title}`} data-guided={s.id} data-guided-ended>
      <div class="guided-line">
        <strong class="guided-title">{s.title}</strong>
        <span class="guided-where m-meta">
          Ended at {clockWords(clockOf(s, Date.now()))} · {tallyWords(s)}
          {words && (
            <span data-guided-card-line={card.state}>
              {" · "}
              {card.person === chat.me && card.state === "open" && card.seq ? (
                <a
                  href={nav.roomLink(card.room, card.seq)}
                  onClick={(e) => {
                    e.preventDefault();
                    nav.openRoom(card.room, card.seq);
                  }}
                  data-guided-card-open={card.ask}
                >
                  {words}
                </a>
              ) : (
                words
              )}
            </span>
          )}
        </span>
        <span class="chat-call-actions">
          {left > 0 && (
            <Button
              data-guided-continue={s.id}
              onClick={() => {
                setFailed("");
                startGuided(room, { continues: s.id, runner: s.runner, findings: s.findings }).catch((e: Error) => setFailed(e.message));
              }}
            >
              Run the {left} left
            </Button>
          )}
          <Button data-guided-close onClick={close}>
            Close
          </Button>
        </span>
      </div>
      {failed && (
        <p class="chat-call-banner" role="alert" data-guided-failed>
          <span>{failed}</span>
        </p>
      )}
    </section>
  );
}
