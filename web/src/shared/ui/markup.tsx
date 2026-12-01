// A message's text, with a team chat's small Markdown (M74): fenced code
// blocks, `code`, **bold**, *italic* / _italic_, links, and @mentions as
// pills. Only Preact nodes come out, never HTML: whatever someone types
// stays text.

import { Fragment, type ComponentChildren } from "preact";

/** Whether a mention (`@jake`) is the person reading. */
export type IsMe = (token: string) => boolean;

/** `landed`: whether an @token reached someone (a thread message's, #296).
 * Given, only those are marked; the rest stay plain text, so a highlight
 * never promises a notification nobody got. `mark`: words to put in a
 * `<mark>` (a search's, UI audit #169), a global pattern. */
export function Markup({ text, isMe, landed, mark }: { text: string; isMe?: IsMe; landed?: (token: string) => boolean; mark?: RegExp }) {
  const out: ComponentChildren[] = [];
  // Fenced blocks first: nothing inside them is formatted.
  const fence = /```[^\n]*\n?([\s\S]*?)```/g;
  let at = 0;
  let k = 0;
  for (let m = fence.exec(text); m; m = fence.exec(text)) {
    if (m.index > at) out.push(<Lines key={k++} text={text.slice(at, m.index)} isMe={isMe} landed={landed} mark={mark} />);
    out.push(
      <pre key={k++} class="msg-code">
        {m[1].replace(/\n$/, "")}
      </pre>,
    );
    at = m.index + m[0].length;
  }
  if (at < text.length) out.push(<Lines key={k++} text={text.slice(at)} isMe={isMe} landed={landed} mark={mark} />);
  return <>{out}</>;
}

/** Text between code blocks, trimmed of the newlines around the blocks. */
function Lines({ text, isMe, landed, mark }: { text: string; isMe?: IsMe; landed?: (token: string) => boolean; mark?: RegExp }) {
  const t = text.replace(/^\n/, "").replace(/\n$/, "");
  if (!t) return null;
  return <p class="thread-text">{inline(t, isMe, landed, undefined, mark)}</p>;
}

/** `s`, each match of `mark` in a `<mark>`. */
function marked(s: string, mark: RegExp | undefined, key: () => number): ComponentChildren[] {
  if (!mark) return [s];
  const out: ComponentChildren[] = [];
  let at = 0;
  for (const m of s.matchAll(mark)) {
    if (!m[0]) continue;
    if (m.index! > at) out.push(s.slice(at, m.index));
    out.push(<mark key={`m${key()}`}>{m[0]}</mark>);
    at = m.index! + m[0].length;
  }
  if (at < s.length) out.push(s.slice(at));
  return out;
}

// One pattern for every inline form; the first group that matched says
// which. Order matters: code before the rest, so `**x**` in code stays.
const INLINE =
  /(`[^`\n]+`)|(\*\*[^*\n]+\*\*)|((?:^|(?<=[\s(]))[*_][^*_\s][^*_\n]*[*_](?=$|[\s.,;:!?)]))|(https?:\/\/[^\s<>()]+[^\s<>().,;:!?'"])|((?:^|(?<=[^\w]))@[\w.-]*\w(?:\/[\w.-]*\w)?)/g;

// The forge pass (PR and issue bodies) adds two forms after those: a
// `[text](url)` link and a `#N` reference.
const FORGE_INLINE = new RegExp(`${INLINE.source}|(\\[([^\\]\\n]+)\\]\\(([^)\\s]+)\\))|((?:^|(?<=[^\\w]))#\\d+\\b)`, "g");

// A Doc (#965) adds one more, after those: `![alt](assets/<name>)`, a
// picture of the Doc's. Only that target has the form: `http://`, `data:` and
// `../` images are not matched, so they stay text and are never fetched. (The
// name is `assets.rs`'s, with a lowercase picture extension.)
const DOC_INLINE = new RegExp(
  `${FORGE_INLINE.source}|(!\\[([^\\]\\n]*)\\]\\((assets/(?=[A-Za-z0-9][A-Za-z0-9_.-]{0,99}\\))[^)]*\\.(?:png|jpe?g|gif|webp))\\))`,
  "g",
);

/** The forge-only pass of `inline`: `[text](url)` links and `#N` references.
 * `refs` is the URL a reference's number goes after (`…/issues/`), or null
 * to leave `#N` as text. `image`: a Doc's picture, given its target
 * (`assets/x.png`), its alt text and a key; without it an image is a link. */
export type ForgeInline = {
  refs: string | null;
  image?: (src: string, alt: string, key: number) => ComponentChildren;
  /** What the plain text between forms becomes (chat's `:joy:` as 😂). */
  text?: (s: string) => string;
  /** Chat's: a machine's icon for `@word` when it names a machine that
   * heard the message (#428), else null. Such a mention may go on with
   * `/session`, and the chip then holds both. */
  machine?: (word: string) => ComponentChildren;
  /** Chat's agents' rooms (Arugula #1522): a tag at the start of `from`
   * (`@Design lift`, which may hold spaces), drawn as `node`, and how much
   * of `from` it is; null for none. */
  tag?: (from: string) => { len: number; node: ComponentChildren } | null;
  /** Chat's (Arugula #1749): a bare link, or a bare `pdc_…` / `brd_…` id in
   * the text, drawn as the chip of what it names, or null to leave it. */
  chip?: (ref: string) => ComponentChildren;
};

/** A Doc's or a board's id, said on its own in a message (Arugula #1749):
 * not inside a word, a path or another id. */
const BARE_ID = /(?<![\w/#-])(?:pdc|brd)_[0-9a-f]{8,64}(?![\w-])/g;

/** `s` with the ids `chip` draws as chips, the text between as `rest`
 * makes it. */
function chipped(s: string, chip: NonNullable<ForgeInline["chip"]>, rest: (t: string) => ComponentChildren[], key: () => number): ComponentChildren[] {
  const out: ComponentChildren[] = [];
  let at = 0;
  for (const m of s.matchAll(BARE_ID)) {
    const node = chip(m[0]);
    if (node == null) continue;
    if (m.index! > at) out.push(...rest(s.slice(at, m.index)));
    out.push(<Fragment key={`c${key()}`}>{node}</Fragment>);
    at = m.index! + m[0].length;
  }
  if (at === 0) return rest(s);
  if (at < s.length) out.push(...rest(s.slice(at)));
  return out;
}

/** Only these hrefs come out of a body: whoever opened the PR wrote it. */
const safeHref = (u: string) => /^https?:\/\/[^\s/]/i.test(u);

export function inline(text: string, isMe?: IsMe, landed?: (token: string) => boolean, forge?: ForgeInline, mark?: RegExp): ComponentChildren[] {
  const out: ComponentChildren[] = [];
  const emoji = forge?.text ?? ((s: string) => s);
  let at = 0;
  let k = 0;
  const words = (t: string) => marked(emoji(t), mark, () => k++);
  const chip = forge?.chip;
  const say = chip ? (t: string) => chipped(t, chip, words, () => k++) : words;
  for (const m of text.matchAll(forge ? (forge.image ? DOC_INLINE : FORGE_INLINE) : INLINE)) {
    const i = m.index!;
    // Inside a tag that went on past its first word.
    if (i < at) continue;
    const tag = m[5] !== undefined && forge?.tag ? forge.tag(text.slice(i)) : null;
    if (i > at) out.push(...say(text.slice(at, i)));
    if (tag) {
      out.push(<Fragment key={k++}>{tag.node}</Fragment>);
      at = i + tag.len;
      continue;
    }
    let s = m[0];
    if (m[1]) out.push(<code key={k++}>{s.slice(1, -1)}</code>);
    else if (m[2]) out.push(forge ? <strong key={k++}>{inline(s.slice(2, -2), isMe, landed, forge)}</strong> : <b key={k++}>{inline(s.slice(2, -2), isMe, landed, undefined, mark)}</b>);
    else if (m[3]) out.push(forge ? <em key={k++}>{inline(s.slice(1, -1), isMe, landed, forge)}</em> : <i key={k++}>{inline(s.slice(1, -1), isMe, landed, undefined, mark)}</i>);
    else if (m[4]) {
      const c = chip?.(s);
      out.push(
        c != null ? (
          <Fragment key={k++}>{c}</Fragment>
        ) : (
          <a key={k++} href={s} target="_blank" rel="noopener noreferrer">
            {s}
          </a>
        ),
      );
    }
    else if (m[6]) {
      if (safeHref(m[8]))
        out.push(
          <a key={k++} href={m[8]} target="_blank" rel="noopener noreferrer">
            {inline(m[7], isMe, landed, forge)}
          </a>,
        );
      else out.push(s);
    } else if (m[10]) out.push(forge!.image!(m[12], m[11], k++));
    else if (m[9]) {
      if (forge?.refs)
        out.push(
          <a key={k++} href={forge.refs + s.slice(1)} target="_blank" rel="noopener noreferrer">
            {s}
          </a>,
        );
      else out.push(s);
    } else {
      // `@machine/session` goes on past the word control resolves (#429).
      const slash = s.indexOf("/");
      const word = (slash < 0 ? s : s.slice(0, slash)).slice(1).toLowerCase();
      const icon = forge?.machine?.(word);
      // Not a machine's: only the word is a mention, as before the sessions.
      if (slash >= 0 && !icon) s = s.slice(0, slash);
      if (icon)
        out.push(
          <span key={k++} class="mention mention-machine">
            {icon}
            {s}
          </span>,
        );
      else if (landed && !landed(word))
        // Marked still, but as one that reached nobody (#296).
        out.push(
          <span key={k++} class="mention-missed" title="This reached no one: nobody by that name sees this thread">
            {s}
          </span>,
        );
      else
        out.push(
          <span key={k++} class={isMe?.(word) ? "mention me" : "mention"}>
            {s}
          </span>,
        );
    }
    at = i + s.length;
  }
  if (at < text.length) out.push(...say(text.slice(at)));
  return out;
}

/** The token that @mentions a person, as the daemon matches it
 * (threads.rs `names`): their first name, or the part before the `@`. */
export function mentionToken(name: string): string {
  const first = name.trim().split(/\s+/)[0] ?? "";
  return first.split("@")[0].toLowerCase().replace(/[^\w.-]/g, "");
}
