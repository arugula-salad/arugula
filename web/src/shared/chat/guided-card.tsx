// A guided session's card (Arugula #2243): what control raises for its
// runner as it ends. The summary (each step passed, snagged, skipped or not
// run, and its time against its budget) and one proposed row per snag or
// note, in the tester's words, each with its step, its time in the
// recording and a "Done when". Every row starts ticked: untick one, open
// one to edit it, or merge it into the one above; then **File N rows on
// {board}** files them in one approval, or **Not now** files none. Either
// way the summary goes on the guided session's findings issue. **Dismiss**,
// in every state, closes it with nothing filed or posted (Arugula #2355). Answered,
// it's the rows each with the issue it became. Needs you draws it in a
// row's body; the staff room, in its approval card. Each row keeps a place
// for its clips: the recording around each of its snags and notes, cut on
// the machine that holds it, each a player with its still (Arugula #2244).

import { useState } from "preact/hooks";
import type { GuidedCard, GuidedFile, GuidedMark, GuidedRow } from "../proto";
import { Row } from "../kit/row";
import { Button } from "../kit/button";
import { TextField } from "../kit/field";
import { clockWords } from "./guided-words.ts";
import { atWords, draftsOf, fileLabel, fileOf, filedWords, kept, mergeUp, over, rowKind, stepTime, tally, timesWhere, tookWords, type RowDraft } from "./guided-card-words";

/** What its person answers: File (Approve), Not now (Deny), or Dismiss. */
export type GuidedChoice = "Approve" | "Deny" | "Dismiss";

const STEP_MARK = { passed: "done", snagged: "failing", skipped: "waits", open: "idle" } as const;

/** Its summary: the tally, the time, and each step folded behind a row. */
function Summary({ c }: { c: GuidedCard }) {
  const [steps, setSteps] = useState(false);
  const s = c.summary;
  const late = s.steps.filter(over).length;
  const left = s.steps.filter((st) => st.state === "open" || st.state === "skipped");
  return (
    <section data-guided-summary>
      <p>
        <strong>{c.title}</strong> · <span data-guided-tally>{tally(s)}</span> · <span class="dim">{tookWords(s)}</span>
      </p>
      {c.rows.length > 0 && <p class="dim">{timesWhere(c)}.</p>}
      {c.clips_note && (
        <p class="dim" data-guided-clips-note>
          No clips of the recording: {c.clips_note}
        </p>
      )}
      {s.steps.length > 0 && (
        <Row
          title="Each step"
          meta={[...(late ? [`${late} over budget`] : []), ...(left.length ? [`${left.length} left for the next run`] : [])]}
          open={steps}
          onClick={() => setSteps(!steps)}
          data-guided-steps
        >
          {s.steps.map((st) => (
            <Row key={st.id} mark={STEP_MARK[st.state]} label={st.id} title={st.title} meta={[stepTime(st)]} data-guided-step={st.id} data-guided-step-state={st.state} />
          ))}
        </Row>
      )}
    </section>
  );
}

// The clips' own layout, here: the card is drawn in Needs you and in chat,
// and chat's stylesheet must not come with it into Needs you.
const CLIPS = { display: "flex", flexWrap: "wrap", gap: "var(--gap)" } as const;
const FIGURE = { margin: 0, width: "min(100%, 360px)" } as const;
const MEDIA = { display: "block", width: "100%", borderRadius: "var(--radius)" } as const;

/** A link the card may draw: control's own file route, or https. */
const drawable = (u: string | undefined) => (u && /^(https:\/\/|\/api\/)/.test(u) ? u : undefined);

/** A row's clips of the recording, each a player with its still
 * (Arugula #2244): those around its marks, so a merged row has its merged
 * rows' too. */
function Clips({ c, marks }: { c: GuidedCard; marks: readonly GuidedMark[] }) {
  const seqs = new Set(marks.map((m) => m.seq));
  const clips = (c.clips ?? []).filter((x) => x.seq != null && seqs.has(x.seq) && (drawable(x.video) || drawable(x.still)));
  if (!clips.length) return null;
  return (
    <div style={CLIPS} data-guided-clips={clips.length}>
      {clips.map((x) => {
        const span = `${clockWords(x.from_ms)} to ${clockWords(x.to_ms)} in the recording`;
        const video = drawable(x.video);
        const still = drawable(x.still);
        return (
          <figure key={x.seq} style={FIGURE} data-guided-clip={x.seq}>
            {video ? <video src={video} poster={still} controls preload="none" aria-label={span} style={MEDIA} /> : <img src={still} alt={span} loading="lazy" style={MEDIA} />}
            <figcaption class="dim">{span}</figcaption>
          </figure>
        );
      })}
    </div>
  );
}

/** One proposed row, while the card is open. */
function Proposed({ c, r, d, first, editing, edit, change, merge, disabled }: { c: GuidedCard; r: GuidedRow; d: RowDraft; first: boolean; editing: boolean; edit: () => void; change: (d: RowDraft) => void; merge: () => void; disabled: boolean }) {
  const merged = d.merged.length ? [`with ${d.merged.length} merged`] : [];
  return (
    <Row
      kind={d.keep ? "need" : "plain"}
      lead={<input type="checkbox" checked={d.keep} disabled={disabled} aria-label={`File ${d.title}`} data-guided-keep={d.id} onClick={(e) => e.stopPropagation()} onChange={() => change({ ...d, keep: !d.keep })} />}
      label={rowKind(r)}
      title={d.title}
      meta={[atWords(r.marks), ...merged]}
      open={editing}
      onClick={edit}
      data-guided-row={d.id}
      data-guided-row-kept={d.keep ? "" : undefined}
    >
      <TextField label="Title" value={d.title} onInput={(title) => change({ ...d, title })} disabled={disabled} data-guided-title={d.id} />
      <TextField label="In their words" value={d.words} lines={3} onInput={(words) => change({ ...d, words })} disabled={disabled} data-guided-words={d.id} />
      <TextField label="Done when" value={d.done_when} onInput={(done_when) => change({ ...d, done_when })} disabled={disabled} data-guided-done-when={d.id} />
      <Clips c={c} marks={r.marks} />
      {!first && (
        <div class="k-row-actions">
          <Button disabled={disabled} onClick={merge} data-guided-merge={d.id}>
            Merge into the row above
          </Button>
        </div>
      )}
    </Row>
  );
}

/** The card's body. `answer` sends Approve (with what changed), Deny or,
 * where control offers it (`dismiss`), Dismiss; `mine` is false for anyone
 * but its person, who only reads it. */
export function GuidedCardBody({ c, state, mine, dismiss, answer }: { c: GuidedCard; state: string; mine: boolean; dismiss?: boolean; answer?: (choice: GuidedChoice, file?: GuidedFile) => Promise<void> }) {
  const [drafts, setDrafts] = useState(() => draftsOf(c));
  const [editing, setEditing] = useState<string | null>(null);
  const [board, setBoard] = useState<string | null>(c.board?.id ?? null);
  const [busy, setBusy] = useState<GuidedChoice | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const rowOf = (id: string) => c.rows.find((r) => r.id === id)!;

  if (state !== "open" || !mine || !answer) {
    const done = state !== "open";
    return (
      <div data-guided-card={c.session} data-guided-card-state={state}>
        <Summary c={c} />
        {done && (
          <p class="dim" data-guided-filed>
            {filedWords(c, state)}
          </p>
        )}
        {c.rows.map((r) => {
          const n = r.filed?.number;
          const meta = [atWords(r.marks), ...(r.filed?.error ? [`not filed: ${r.filed.error}`] : [])];
          const clips = (c.clips ?? []).some((x) => r.marks.some((m) => m.seq === x.seq));
          return (
            <Row key={r.id} kind={done ? "done" : "plain"} label={n != null ? `#${n}` : rowKind(r)} title={r.title} meta={meta} open={clips || undefined} data-guided-row={r.id} data-guided-row-filed={n ?? undefined}>
              {clips && <Clips c={c} marks={r.marks} />}
            </Row>
          );
        })}
        {!done && <p class="dim">Waiting for its person to file them.</p>}
      </div>
    );
  }

  const keep = kept(drafts);
  const boardTitle = c.boards.find((b) => b.id === board)?.title ?? (board === c.board?.id ? c.board?.title : null);
  const send = async (choice: GuidedChoice) => {
    setBusy(choice);
    setSaid(null);
    try {
      await answer(choice, choice === "Approve" ? fileOf(c, drafts, board) : undefined);
    } catch (e) {
      setSaid((e as Error).message);
    } finally {
      setBusy(null);
    }
  };
  return (
    <div data-guided-card={c.session} data-guided-card-state="open">
      <Summary c={c} />
      {c.rows.length > 0 ? (
        <section data-guided-rows={drafts.length}>
          <strong>Proposed rows</strong>
          {drafts.map((d, n) => (
            <Proposed
              key={d.id}
              c={c}
              r={{ ...rowOf(d.id), marks: [rowOf(d.id), ...d.merged.map(rowOf)].flatMap((x) => x.marks).sort((a, b) => a.seq - b.seq) }}
              d={d}
              first={n === 0}
              editing={editing === d.id}
              edit={() => setEditing(editing === d.id ? null : d.id)}
              change={(x) => setDrafts(drafts.map((y) => (y.id === x.id ? x : y)))}
              merge={() => setDrafts(mergeUp(drafts, d.id))}
              disabled={busy !== null}
            />
          ))}
          {(c.more ?? 0) > 0 && <p class="dim">{c.more} more snags and notes are only in the summary on its issue.</p>}
        </section>
      ) : (
        <p class="dim" data-guided-rows="0">
          No snags or notes, so no rows to file.
        </p>
      )}
      {c.rows.length > 0 && (c.boards.length > 1 || !c.board) && (
        <label class="k-field" data-guided-board>
          File on
          <select class="field" value={board ?? ""} disabled={busy !== null} onChange={(e) => setBoard(e.currentTarget.value || null)}>
            {!board && <option value="">Pick a board</option>}
            {c.board && !c.boards.some((b) => b.id === c.board!.id) && <option value={c.board.id}>{c.board.title}</option>}
            {c.boards.map((b) => (
              <option key={b.id} value={b.id}>
                {b.title}
              </option>
            ))}
          </select>
        </label>
      )}
      {said && (
        <p class="bad" role="alert" data-guided-said>
          {said}
        </p>
      )}
      <div class="k-row-actions" role="group" aria-label="File the rows">
        {c.rows.length > 0 && (
          <Button kind="primary" disabled={busy !== null || !keep.length || !board} onClick={() => void send("Approve")} data-guided-file={keep.length}>
            {busy === "Approve" ? "Filing…" : fileLabel(keep.length, boardTitle)}
          </Button>
        )}
        <Button disabled={busy !== null} onClick={() => void send("Deny")} data-guided-not-now>
          {busy === "Deny" ? "Posting…" : c.rows.length ? "Not now" : "Post the summary"}
        </Button>
        {dismiss && (
          <Button disabled={busy !== null} onClick={() => void send("Dismiss")} data-guided-dismiss>
            {busy === "Dismiss" ? "Dismissing…" : "Dismiss"}
          </Button>
        )}
      </div>
    </div>
  );
}
