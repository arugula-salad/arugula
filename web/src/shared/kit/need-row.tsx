// NeedRow (kit §4.1, 3): the A2P row (an agent asks a person, or waits on
// them), shared by the Overview, the Inbox, a board, a card and Machines.
// It takes the wire's item as it is (kind, from, for, subject, lines,
// answer, escalated; a to-do's how) and answers in place: a question's
// options, a permission's Allow/Deny, a folder's trust, an approval's
// Start/Not now, a to-do's Done/Can't with a note, or (a question with no
// options) a typed answer, sent as an option with no id; a question whose
// asker takes words too (`answer.typed`) offers "Something else…" beside its
// options, which opens that box (Arugula #2048). Answered, it is a dim
// receipt. A to-do's note is checked as it's typed: one that looks like a
// secret says so, and isn't sent until it's gone. A teammate's row is
// neutral: no tick, and its mark is dim, not amber (Arugula #1469). It holds
// at a third of a wide screen or a phone (360–480px): put rows in a
// `NeedList`, and the meta wraps under the title.
//
// Each item has the same parts (Arugula #2226): its title, two lines when
// closed and whole when open, on a line of its own under the mark and kind;
// closed, a one-line summary under it, the why's first sentence, marked "more
// below" when there is more; open, its why and its description (an
// approval's terms) in a panel labelled "why", and a to-do's how in its well,
// each shown whole up to a cutoff and scrolled inside past it, the answers
// under them; at most four answers; and `go` (Open, saying where), a link on
// a footer line of its own, apart from the answers.
//
// A why reads as a chat message (#1622): its Markdown, a long link shortened
// (a Doc's to its title). Options wrap in a row; the recommended one carries
// a quiet label.
//
// The keys (`a`, `x`, `D`; #1534) are shown on the buttons, as trailing
// keycaps; the screen's key table binds them, and presses a row's answer by its `data-answer` (the
// option's place: 0 is `a` or `D`, 1 is `x`), only in a row that's open and
// focused (#1593). An option may carry `data-*` of its own (a card's
// `data-proposal-approve`) and be `busy` while it's sent: its button is
// `aria-busy`, and every answer waits for it (Arugula #2192). `extra` holds what a row
// can do besides answer (a PR's Review), `go` where it leads (Open), and
// `children` what a place shows under its lines (a diff, a gate's why).
// `held` says why the reader can't answer it here (Arugula #1860: the page
// only watches its session, as remote input off holds it), in place of its
// answers, so nothing is offered that would be refused.
//
// An agent's own question (M6c) is a row too, given as its `ask`: Claude's
// AskUserQuestion (one or several questions; buttons for one answer,
// checkboxes for several, an "Other" box, option previews in mono), any
// other form drawn from its JSON Schema, or a sign-in link. Its answer is
// the form's fields, as the daemon reads them: `question_<n>` (a label, or
// a list of them) and `question_<n>_custom`, or the schema's own keys.

import type { ComponentChildren, JSX } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { ChatMarkdown } from "../chat/chat-markdown";
import { projectDocs } from "../docs/store";
import { headline, type Ask, type AskActions, type Question, type Schema } from "../ask";
import { looksSecret } from "../secret-like";
import { webLink } from "../web-link";
import { Button } from "./button";
import { TextField } from "./field";
import { Row } from "./row";
import type { State } from "./state-mark";
import { Well } from "./well";
import "./kit.css";

export type NeedKind = "ask" | "permission" | "trust" | "approval" | "todo" | (string & {});

export interface NeedOption {
  id: string;
  label: string;
  /** The asker's pick: a quiet label on its button. */
  recommended?: boolean;
  /** Being sent: `aria-busy`, and no answer is pressed meanwhile. */
  busy?: boolean;
  /** Its button's own `data-*`, for a place's hooks. */
  data?: { [d: `data-${string}`]: unknown };
}

/** One item of the A2P wire, as the row draws it. */
export interface Need {
  kind: NeedKind;
  /** The question: two lines on a closed row, whole on an open one. */
  title: string;
  /** Who it's from, in words ("Design lift · claude@dust"): what a closed
   * row with a summary leads with, in place of its title (Arugula #2226). */
  source?: string;
  from: { agent?: string; machine?: string; name?: string; account?: string };
  /** Who it's for: "you", or a teammate's name (neutral, no amber). */
  for: string;
  subject?: { kind: string; id: string; url?: string };
  /** The decision's lines: the question, the command, the folder, the why. */
  lines?: string[];
  /** Why it's asked: a board ask's, or an approval's or to-do's `Why: …`
   * line. Markdown, drawn as chat draws a message. */
  why?: string;
  /** `even`: no option is the default (a board's ask, whose answer starts
   * work, #1593): each is a plain button, the recommended one labelled so.
   * `typed`: its asker takes your own words too, so "Something else…" opens
   * a box beside the options (Arugula #2048). */
  answer?: { via: "card" | "todo"; options?: NeedOption[]; even?: boolean; typed?: boolean };
  escalated?: boolean;
  /** A to-do's how: one string with newlines, copied as is. */
  how?: string;
  /** How long ago it asked: "7m". */
  age: string;
}

/** What answered it, for the receipt. */
export interface Receipt {
  what: string;
  by: string;
  at: string;
  note?: string;
}

/** A receipt in words: "Done by you 3:41 PM · swapped to PETG". */
export const receiptLine = (r: Receipt) => `${r.what} by ${r.by}${r.at ? ` ${r.at}` : ""}${r.note ? ` · ${r.note}` : ""}`;

/** The answers a kind offers when the item names none. */
const DEFAULTS: Record<string, [NeedOption, NeedOption]> = {
  permission: [
    { id: "allow", label: "Allow" },
    { id: "deny", label: "Deny" },
  ],
  trust: [
    { id: "trust", label: "Trust" },
    { id: "not-now", label: "Not now" },
  ],
  approval: [
    { id: "start", label: "Start" },
    { id: "not-now", label: "Not now" },
  ],
  todo: [
    { id: "done", label: "Done" },
    { id: "cant", label: "Can't" },
  ],
};

const KEYS = ["a", "x"];

/** The most answers a row offers (Arugula #2226): a board ask's cap. */
export const OPTIONS_MAX = 4;

/** A why's first sentence, as plain words, for a closed row's summary:
 * Markdown's marks dropped, up to the first stop or line break. */
export function summaryOf(why: string): string {
  const plain = why
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*_`>#]+/g, "")
    .trim();
  const line = plain.split(/\n/)[0]!.trim();
  const stop = /[.!?](?=\s|$)/.exec(line);
  return stop ? line.slice(0, stop.index + 1) : line;
}

/** "asks you", "waits on you", "asks Jake". */
export function who(n: Pick<Need, "kind" | "for">): string {
  return `${n.kind === "todo" ? "waits on" : "asks"} ${n.for}`;
}

/** An agent's question as a row's words: its headline, for you. */
export function askNeed(ask: Ask, age: string): Need {
  return { kind: ask.kind === "url" ? "sign-in" : ask.kind === "form" ? "form" : "ask", title: headline(ask), from: { agent: ask.agent }, for: "you", age };
}

export function NeedRow({
  need,
  item,
  open,
  selected,
  onToggle,
  onAnswer,
  receipt,
  extra,
  go,
  ask,
  actions,
  meta: metaOf,
  mark,
  children,
  held,
  inert,
  keyed = true,
  ...data
}: {
  need: Need;
  /** Held in place while it goes (a list under the pointer): seen, not pressed. */
  inert?: boolean;
  /** An agent's question (or form, or link): drawn in the body and answered there, through `actions`. */
  ask?: Ask;
  actions?: AskActions;
  /** What the line says after the title, instead of who it's for (a place's own words: where, how many); the age still ends it. */
  meta?: ComponentChildren[];
  /** The mark, where the row's kind isn't an ask or a wait (a failure, a finish), or a mark of its own (a PR's `PrMark`, Arugula #1629). */
  mark?: State | JSX.Element;
  /** Under the lines, before the answers: what a place shows of it (a diff, a gate's why). */
  children?: ComponentChildren;
  /** Why the reader can't answer it here: said in place of its answers, which aren't offered. */
  held?: ComponentChildren;
  [data: `data-${string}`]: unknown;
  /** The item's id, as `data-need-item`, for the screen's keys. */
  item?: string;
  /** The keys' row: a ring, as a picked surface has. */
  selected?: boolean;
  /** Its answers' keys are bound here, so their keycaps show (Arugula #1654: a list on a page whose keys are its own shows none). */
  keyed?: boolean;
  open?: boolean;
  onToggle?: () => void;
  /** The option picked, and a to-do's note. */
  onAnswer?: (option: NeedOption, note?: string) => void;
  receipt?: Receipt;
  extra?: ComponentChildren;
  /** Where it leads (Open): a link at the end of the answers' line, apart from them. */
  go?: ComponentChildren;
}) {
  const [note, setNote] = useState("");
  const [copied, setCopied] = useState(false);
  // "Something else…" pressed: the typed box shows beside the options.
  const [other, setOther] = useState(false);
  const mine = need.for === "you";
  const todo = need.kind === "todo";
  // Closed: the why's first sentence under the title, and whether there's more.
  const summary = !open && !receipt && need.why ? summaryOf(need.why) : "";
  // Closed with a summary, who it's from leads, and the question waits for the open row.
  const from = summary && need.source ? need.source : "";
  const meta: ComponentChildren[] = [];
  // Open, who it's from opens the line, over the whole question.
  if (open && need.why && need.source && need.source !== need.subject?.id) meta.push(<span class="m-meta">{need.source}</span>);
  if (metaOf) meta.push(...metaOf);
  else if (receipt) meta.push(receiptLine(receipt));
  else meta.push(<span class={mine ? "k-needs" : undefined}>{who(need)}</span>);
  if (need.escalated) meta.push("escalated");
  if (need.subject?.id && need.subject.id !== from) meta.push(<span class="m-id">{need.subject.id}</span>);
  if (need.age) meta.push(<span class="m-meta">{need.age}</span>);

  // The note's check, as it's typed: what it looks like, if a secret.
  const secret = todo ? looksSecret(note) : null;
  const options = (need.answer?.options?.length ? need.answer.options : (DEFAULTS[need.kind] ?? [])).slice(0, OPTIONS_MAX);
  // One answer is being sent: none is pressed meanwhile.
  const sending = options.some((o) => o.busy);
  const more = !!summary && (need.why!.trim().length > summary.length + 1 || !!need.lines?.length || !!need.how);
  // Your own words, sent as an option with no id: the answer of a question
  // with no options, or under its options once Something else… is pressed.
  const typed = (
    <>
      <TextField label="Your answer" value={note} onInput={setNote} autoFocus={other} onEnter={() => note.trim() && onAnswer?.({ id: "", label: note.trim() })} data-need-typed />
      <div class="k-row-actions">
        <Button kind="primary" disabled={!note.trim()} onClick={() => onAnswer?.({ id: "", label: note.trim() })} data-need-send>
          Send
        </Button>
      </div>
    </>
  );
  // Its description: the lines, a permission's command in a well.
  const lines = need.lines?.map((l, i) =>
    need.kind === "permission" && i === 0 ? (
      <Well key={i} label="command">
        <pre>{l}</pre>
      </Well>
    ) : (
      <p key={i} data-need-line={i}>
        {l}
      </p>
    ),
  );
  const copy = () => {
    void navigator.clipboard?.writeText(need.how ?? "");
    setCopied(true);
  };
  return (
    <Row
      kind={receipt ? "done" : mine ? "need" : "plain"}
      mark={receipt ? "done" : (mark ?? (todo ? "waits" : "asks"))}
      label={need.kind}
      title={from || need.title}
      sub={
        summary ? (
          <>
            <span>{summary}</span>
            {more ? <span class="k-needs" data-need-below>more below</span> : null}
          </>
        ) : undefined
      }
      meta={meta}
      open={receipt && !children ? undefined : open}
      onClick={onToggle}
      data-need={need.kind}
      data-need-for={mine ? "you" : need.for}
      data-need-item={item}
      data-selected={selected || undefined}
      data-ask={ask?.id}
      inert={inert}
      {...data}
    >
      {need.why ? (
        <div class="k-need-why" data-need-why>
          <span class="k-well-label">why</span>
          <Body>
            <Why text={need.why} />
            {lines}
          </Body>
        </div>
      ) : need.lines?.length ? (
        <Body>{lines}</Body>
      ) : null}
      {need.how ? (
        <Well label="how">
          <Body>
            <pre>{need.how}</pre>
          </Body>
          <div class="k-row-actions">
            <Button onClick={copy}>{copied ? "Copied" : "Copy"}</Button>
          </div>
        </Well>
      ) : null}
      {children}
      {held ? (
        <p data-need-held>
          {held}
        </p>
      ) : null}
      {ask && actions ? (
        <AskBody ask={ask} actions={actions} more={extra} />
      ) : null}
      {todo && mine ? (
        <TextField
          label="Note"
          hint="no secrets"
          warn={secret ? `That looks like ${secret}: leave it out` : undefined}
          value={note}
          onInput={setNote}
          onEnter={() => !secret && !sending && onAnswer?.(options[0]!, note)}
        />
      ) : null}
      {!ask && mine && !todo && !options.length && onAnswer ? typed : null}
      {!ask && ((mine && !held && options.length) || extra) ? (
        <div class="k-row-actions">
          {mine && !held
            ? options.map((o, i) => (
                <Button
                  key={o.id}
                  kind={i === 0 && !need.answer?.even ? "primary" : "plain"}
                  keys={!keyed ? undefined : todo ? (i === 0 ? "D" : undefined) : KEYS[i]}
                  {...o.data}
                  data-answer={i}
                  aria-busy={o.busy || undefined}
                  disabled={!!secret || sending}
                  onClick={() => onAnswer?.(o, todo ? note : undefined)}
                >
                  <span class="k-need-option">{o.label}</span>
                  {o.recommended ? <span class="k-need-rec">recommended</span> : null}
                </Button>
              ))
            : null}
          {mine && !held && need.answer?.typed && !other && onAnswer ? (
            <Button onClick={() => setOther(true)} data-need-other>
              Something else…
            </Button>
          ) : null}
          {extra}
        </div>
      ) : null}
      {!ask && mine && !todo && !held && options.length > 0 && other && onAnswer ? typed : null}
      {go ? <div class="k-need-go">{go}</div> : null}
    </Row>
  );
}

/** A Doc's address in a why (`/p/prj_…/docs/pdc_…`, each id maybe slugged): its project and its id. */
const DOC_LINK = /\/p\/(prj_[0-9a-z]+)[^/\s]*\/docs\/(pdc_[0-9a-z]+)/;
/** A bare link, as chat finds one, not already a Markdown link's target or in code. */
const BARE = /(`[^`\n]+`|```[\s\S]*?```)|(?<![(<[])(https?:\/\/[^\s<>()]+[^\s<>().,;:!?'"])/g;
/** Projects whose Docs' titles were asked for, once a page. */
const titled = new Set<string>();

/** A why's long links as Markdown links with short words: a Doc's title
 * (else its id), else its host and its last part. */
export function shortLinks(text: string, title: (doc: string) => string | undefined): string {
  return text.replace(BARE, (all, code: string | undefined, url: string | undefined) => {
    if (code || !url) return all;
    const doc = DOC_LINK.exec(url);
    const name = doc ? (title(doc[2]) ?? `Doc ${doc[2].slice(0, 12)}…`) : url.length > 48 ? shortUrl(url) : null;
    return name ? `[${name.replace(/[[\]]/g, "")}](${url})` : url;
  });
}

/** `github.com/…/pull/3061`: its host and its last part, at most 24 characters of that. */
function shortUrl(url: string): string {
  const u = new URL(url);
  const last = u.pathname.split("/").filter(Boolean).pop() ?? "";
  return `${u.host}${last ? `/…/${last.length > 24 ? `${last.slice(0, 23)}…` : last}` : ""}`;
}

/** An item's why and description (Arugula #2226): whole up to the cutoff,
 * then scrolled inside, a fade at its foot until its end is reached. */
function Body({ children }: { children: ComponentChildren }) {
  const box = useRef<HTMLDivElement>(null);
  const [long, setLong] = useState(false);
  const [end, setEnd] = useState(false);
  const fit = () => {
    const el = box.current;
    if (!el) return;
    setLong(el.scrollHeight > el.clientHeight + 1);
    setEnd(el.scrollTop + el.clientHeight >= el.scrollHeight - 2);
  };
  useLayoutEffect(fit);
  return (
    <div ref={box} class="k-need-body" data-need-body data-long={long || undefined} data-end={end || undefined} onScroll={fit}>
      {children}
    </div>
  );
}

/** An item's why (#1622): chat's Markdown, its links short. */
function Why({ text }: { text: string }) {
  const [, redraw] = useState(0);
  // Its Docs' titles: each project's list read once, and drawn again as titles come.
  useEffect(() => {
    const off = projectDocs.subscribe(() => redraw((n) => n + 1));
    for (const m of text.matchAll(new RegExp(DOC_LINK, "g")))
      if (!projectDocs.title(m[2]) && !titled.has(m[1])) {
        titled.add(m[1]);
        projectDocs.list(m[1]).catch(() => {});
      }
    return off;
  }, [text]);
  return <ChatMarkdown text={shortLinks(text, projectDocs.title)} />;
}

/** Need rows in a column that may be a third of the screen: under 480px
 * each row's meta wraps under its title. */
export function NeedList({ label, class: place, children }: { label: string; /** Its place on the page (a rail's strip on a phone). */ class?: string; children: ComponentChildren }) {
  return (
    <div class={place ? `k-need-list ${place}` : "k-need-list"} role="group" aria-label={label} data-kit="need-list">
      {children}
    </div>
  );
}

// ---- An agent's question, form or sign-in link, in a row's body.

/** The body of an `ask` row (its row is `data-ask`): a dialog named by its headline. */
function AskBody({ ask, actions, more }: { ask: Ask; actions: AskActions; more?: ComponentChildren }) {
  return (
    <div class="k-ask" role="dialog" aria-label={headline(ask)}>
      {ask.kind === "questions" && ask.questions ? (
        <Questions ask={ask} questions={ask.questions} actions={actions} more={more} />
      ) : ask.kind === "url" ? (
        <SignIn ask={ask} actions={actions} more={more} />
      ) : (
        <SchemaForm ask={ask} actions={actions} more={more} />
      )}
    </div>
  );
}

/** Its answers: Submit, Skip (or the place's words for them), Answer in terminal, and the place's own. No Stop: one Stop an agent, its own (Lift 6a). */
function AskButtons({ actions, submit, disabled, labels, more }: { actions: AskActions; submit?: () => void; disabled?: boolean; labels?: { submit: string; decline: string }; more?: ComponentChildren }) {
  return (
    <div class="k-row-actions">
      {submit && (
        <Button kind="primary" data-ask-submit disabled={disabled} onClick={submit}>
          {labels?.submit ?? "Submit"}
        </Button>
      )}
      <Button data-ask-decline onClick={() => actions.decline()}>
        {labels?.decline ?? "Skip"}
      </Button>
      {actions.terminal && (
        <Button title="Claude Code shows its own picker" onClick={() => actions.terminal!()}>
          Answer in terminal
        </Button>
      )}
      {more}
    </div>
  );
}

/** One choice: a radio of one (a button) or a checkbox of several, its label and what it means. */
function Option({ label, description, on, many, pick, show }: { label: string; description?: string; on: boolean; many?: boolean; pick: () => void; show?: () => void }) {
  const words = (
    <>
      <span class="k-ask-label">{label}</span>
      {description && <span class="k-ask-desc">{description}</span>}
    </>
  );
  return many ? (
    <label class="k-ask-option" onFocusIn={show} onPointerDown={show}>
      <input type="checkbox" checked={on} onChange={pick} />
      {words}
    </label>
  ) : (
    <button
      type="button"
      role="radio"
      aria-checked={on}
      class="k-ask-option"
      onFocus={show}
      onClick={() => {
        show?.();
        pick();
      }}
    >
      {words}
    </button>
  );
}

/** Claude's AskUserQuestion: each question its options, an Other box, and a preview of the option picked. */
function Questions({ ask, questions, actions, more }: { ask: Ask; questions: Question[]; actions: AskActions; more?: ComponentChildren }) {
  const [picks, setPicks] = useState<string[][]>(() => questions.map(() => []));
  const [other, setOther] = useState<string[]>(() => questions.map(() => ""));
  const [preview, setPreview] = useState<{ n: number; text: string } | null>(null);
  const toggle = (n: number, q: Question, label: string) => {
    const cur = picks[n]!;
    const next = q.multiSelect ? (cur.includes(label) ? cur.filter((l) => l !== label) : [...cur, label]) : cur[0] === label ? [] : [label];
    setPicks(picks.map((p, i) => (i === n ? next : p)));
  };
  const answered = questions.some((_, n) => picks[n]!.length > 0 || other[n]!.trim() !== "");
  const submit = () => {
    const content: Record<string, unknown> = {};
    questions.forEach((q, n) => {
      if (picks[n]!.length) content[`question_${n}`] = q.multiSelect ? picks[n] : picks[n]![0];
      if (other[n]!.trim()) content[`question_${n}_custom`] = other[n]!.trim();
    });
    actions.answer(content);
  };
  // One question is the row's title: its box says only how to answer it.
  const one = questions.length === 1;
  return (
    <>
      {!one && ask.message && <p data-ask-message>{ask.message}</p>}
      {questions.map((q, n) => (
        <fieldset key={n} class="k-ask-q" data-question={n}>
          {(!one || q.multiSelect) && (
            <legend>
              {!one && (
                <span data-ask-text title={q.header}>
                  {q.question}
                </span>
              )}
              {q.multiSelect && <span class="k-ask-hint m-meta">any of these</span>}
            </legend>
          )}
          <div class="k-ask-options" role={q.multiSelect ? "group" : "radiogroup"} aria-label={q.question}>
            {q.options.map((o) => (
              <Option
                key={o.label}
                label={o.label}
                description={o.description}
                on={picks[n]!.includes(o.label)}
                many={q.multiSelect}
                pick={() => toggle(n, q, o.label)}
                show={o.preview ? () => setPreview({ n, text: o.preview! }) : undefined}
              />
            ))}
          </div>
          {preview?.n === n && (
            <Well label="preview">
              <pre data-ask-preview>{preview.text}</pre>
            </Well>
          )}
          <span class="k-field-box">
            <input
              type="text"
              data-ask-other
              aria-label={`Other: ${q.question}`}
              placeholder={q.multiSelect ? "Other (added to your picks)" : picks[n]!.length ? "A note on your answer (optional)" : "Other"}
              value={other[n]}
              onInput={(e) => {
                const v = e.currentTarget.value;
                setOther(other.map((x, i) => (i === n ? v : x)));
              }}
              onKeyDown={(e) => e.key === "Enter" && answered && submit()}
            />
          </span>
        </fieldset>
      ))}
      <AskButtons actions={actions} submit={submit} disabled={!answered} more={more} />
    </>
  );
}

interface Choice {
  value: string | number;
  label: string;
  description?: string;
}

/** A field's choices: `oneOf`/`anyOf` consts, or `enum` with `enumNames`. */
function choices(f: Schema | undefined): Choice[] | null {
  if (!f) return null;
  const consts = f.oneOf ?? f.anyOf;
  if (consts) return consts.map((c) => ({ value: c.const, label: c.title ?? String(c.const), description: c.description }));
  if (f.enum) return f.enum.map((v, i) => ({ value: v, label: f.enumNames?.[i] ?? String(v) }));
  return null;
}

/** Any other form, from its JSON Schema: choices, checkboxes, numbers, text. */
function SchemaForm({ ask, actions, more }: { ask: Ask; actions: AskActions; more?: ComponentChildren }) {
  const required = new Set(ask.schema?.required ?? []);
  // The daemon's JSON doesn't keep the server's field order (keys come
  // sorted), so what's required comes first.
  const props = Object.entries(ask.schema?.properties ?? {}).sort(([a], [b]) => Number(required.has(b)) - Number(required.has(a)));
  const [values, setValues] = useState<Record<string, unknown>>(() => {
    const v: Record<string, unknown> = {};
    for (const [k, f] of props) if (f.default !== undefined) v[k] = f.default;
    return v;
  });
  const set = (k: string, v: unknown) => setValues({ ...values, [k]: v });
  const filled = (v: unknown) => v !== undefined && v !== "" && !(Array.isArray(v) && v.length === 0);
  const ready = [...required].every((k) => filled(values[k]) || ask.schema?.properties?.[k]?.type === "boolean");
  const submit = () => {
    const content: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(values)) if (filled(v)) content[k] = v;
    actions.answer(content);
  };
  return (
    <>
      {ask.message !== headline(ask) || props.length === 0 ? <p data-ask-message>{ask.message}</p> : null}
      {/* #1067: a Doc's share card says what sharing means, under its question. */}
      {ask.source === "doc" && ask.schema?.description && <p class="k-ask-desc">{ask.schema.description}</p>}
      {props.map(([key, f]) => {
        const label = (
          <span class="k-ask-label">
            {f.title ?? key}
            {required.has(key) && <span class="k-needs"> *</span>}
          </span>
        );
        const desc = f.description && <span class="k-ask-desc">{f.description}</span>;
        const many = f.type === "array" ? choices(f.items) : null;
        const opts = choices(f);
        if (many || opts) {
          const cur = (values[key] as (string | number)[] | undefined) ?? [];
          return (
            <fieldset key={key} class="k-ask-q" data-field={key}>
              <legend>{label}</legend>
              {desc}
              <div class="k-ask-options" role={many ? "group" : "radiogroup"}>
                {(many ?? opts)!.map((c) => (
                  <Option
                    key={String(c.value)}
                    label={c.label}
                    description={c.description}
                    many={!!many}
                    on={many ? cur.includes(c.value) : values[key] === c.value}
                    pick={() => (many ? set(key, cur.includes(c.value) ? cur.filter((x) => x !== c.value) : [...cur, c.value]) : set(key, values[key] === c.value ? undefined : c.value))}
                  />
                ))}
              </div>
            </fieldset>
          );
        }
        if (f.type === "boolean") {
          return (
            <label key={key} class="k-ask-option is-check" data-field={key}>
              <input type="checkbox" checked={values[key] === true} onChange={(e) => set(key, e.currentTarget.checked)} />
              {label}
              {desc}
            </label>
          );
        }
        const value = values[key] === undefined ? "" : String(values[key]);
        const long = f.format === "markdown" || (f.maxLength ?? 0) > 200;
        return (
          <label key={key} class="k-field" data-field={key}>
            {label}
            {desc}
            <span class={long ? "k-field-box is-long" : "k-field-box"}>
              {f.type === "integer" || f.type === "number" ? (
                <input
                  type="number"
                  name={key}
                  min={f.minimum}
                  max={f.maximum}
                  step={f.type === "integer" ? 1 : undefined}
                  value={value}
                  onInput={(e) => {
                    const raw = e.currentTarget.value;
                    set(key, raw === "" ? undefined : Number(raw));
                  }}
                />
              ) : long ? (
                <textarea name={key} rows={6} value={value} onInput={(e) => set(key, e.currentTarget.value)} />
              ) : (
                <input type="text" name={key} value={value} onInput={(e) => set(key, e.currentTarget.value)} />
              )}
            </span>
          </label>
        );
      })}
      {/* M36: a forge draft is sent (with your login) or discarded. #234: an
          agent's invite is sent, or declined with the reason you gave. */}
      <AskButtons
        actions={ask.source === "invite" ? { ...actions, decline: () => actions.answer({ decline: true, ...(filled(values.reason) ? { reason: values.reason } : {}) }) } : actions}
        submit={submit}
        disabled={!ready}
        more={more}
        labels={
          ask.source === "forge"
            ? { submit: "Send", decline: "Discard" }
            : ask.source === "invite"
              ? { submit: "Invite", decline: "Decline" }
              : ask.source === "doc"
                ? { submit: "Share", decline: "Not now" }
                : undefined
        }
      />
    </>
  );
}

/** A sign-in link: open it (and wait for it to finish), or dismiss it. */
function SignIn({ ask, actions, more }: { ask: Ask; actions: AskActions; more?: ComponentChildren }) {
  const url = webLink(ask.url);
  return (
    <>
      {ask.message !== headline(ask) && <p data-ask-message>{ask.message}</p>}
      {url && (
        <p class="m-code" data-ask-url>
          {url}
        </p>
      )}
      <div class="k-row-actions">
        {ask.accepted ? (
          <span class="m-meta">Waiting for it to finish…</span>
        ) : (
          <Button
            kind="primary"
            onClick={() => {
              if (url) window.open(url, "_blank", "noopener");
              actions.answer({});
            }}
          >
            Open link
          </Button>
        )}
        <Button onClick={() => actions.decline()}>Dismiss</Button>
        {more}
      </div>
    </>
  );
}
