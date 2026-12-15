// Reviewing a pull request in place (Arugula #1800): its Files, drawn by the
// diff block's hunks with a "+" on each line that opens a comment box, and
// one Review sheet (Approve, Request changes or Comment) that sends the
// comments held for it. The forge block holds the comments (`line_comment`,
// `unpend`), so they're the same in every client drawing it, and outlast a
// reload; the review takes them. The PR's review threads (Arugula #1789)
// show under their lines, read with the files, and a person's Reply goes
// out at once (`reply`); one on a line a later push changed is listed
// after the file's hunks.

import { useEffect, useRef, useState } from "preact/hooks";
import { useBindings } from "../../shared/keys";
import { control } from "../../shared/controls";
import type { LineComment, Pending, PrFile, PrFiles, ReviewComment, ReviewEvent, ReviewThreads, Viewed } from "../../shared/proto";
import { Hunks, type DiffFile, type Line } from "./diff";
import { byDir, isViewed } from "./pr-files";
import { BlockError, BlockLoading, EmptyState } from "./block-states";
import { Markdown } from "../../shared/ui/markdown";
import { Button } from "../../shared/kit/button";
import { Choice, TextField } from "../../shared/kit/field";
import { Sheet } from "../../shared/kit/sheet";

/** Where a PR's review is read and held: the forge block's methods. */
export interface ReviewSource {
  /** The PR's files, or why they can't be read; `since` a commit, what changed from it to the head. */
  files: (since?: string) => Promise<PrFiles | string>;
  /** The commit of the reader's last review, when the PR has moved on since (Arugula #1789). */
  lastReview?: string;
  pending: Pending[];
  /** Hold a comment; none: it can't be commented on here. */
  add?: (c: LineComment) => Promise<boolean>;
  drop?: (id: string) => Promise<boolean>;
  /** Its review threads (Arugula #1789), or why they can't be read. */
  threads?: () => Promise<ReviewThreads | string>;
  /** Reply in a thread, as the person; none: they can't here. */
  reply?: (to: number, body: string) => Promise<boolean>;
  /** The files marked viewed, each at its blob (Arugula #1789). */
  viewed: Viewed[];
  /** Mark a file viewed at its blob, or not; none: they can't here. */
  view?: (path: string, sha: string, on: boolean) => Promise<boolean>;
  /** When the tab's keys (j, k) apply: focus is in its block. */
  keysWhen?: () => boolean;
}

/** A thread: its first comment and the replies to it, oldest first. */
export interface Thread {
  root: ReviewComment;
  replies: ReviewComment[];
}

/** The review comments as threads, oldest first; a reply whose first comment isn't listed is a thread of its own. */
export function threadsOf(comments: ReviewComment[]): Thread[] {
  const byId = new Map<number, Thread>();
  const out: Thread[] = [];
  for (const c of [...comments].sort((a, b) => a.at - b.at)) {
    const t = c.reply_to !== undefined ? byId.get(c.reply_to) : undefined;
    if (t) t.replies.push(c);
    else {
      const n = { root: c, replies: [] };
      byId.set(c.id, n);
      out.push(n);
    }
  }
  return out;
}

const STATUS: Record<string, DiffFile["status"]> = { added: "added", deleted: "deleted", renamed: "renamed" };
const LETTER: Record<DiffFile["status"], string> = { modified: "M", added: "A", deleted: "D", renamed: "R", untracked: "?", mode: "m" };

const asDiff = (f: PrFile): DiffFile => ({ path: f.path, old: f.old, status: STATUS[f.status] ?? "modified", add: f.add, del: f.del, big: f.big, hunks: f.hunks as DiffFile["hunks"] });

/** The line a diff row comments on: a removed line's old number (left), else its new one. */
const target = (l: Line): { side: "left" | "right"; line: number } => (l[0] === "-" ? { side: "left", line: l[1] } : { side: "right", line: l[2] });

/** "1 line comment", "3 line comments". */
export const lineComments = (n: number) => `${n} line comment${n === 1 ? "" : "s"}`;

/** The Files tab: each changed file opens to its hunks; with `add`, a line's
 * "+" opens a box under it, and held comments show under their line. */
export function PrFilesTab({ src }: { src: ReviewSource }) {
  const [read, setRead] = useState<PrFiles | string | null>(null);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [writing, setWriting] = useState<{ path: string; side: "left" | "right"; line: number } | null>(null);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [threads, setThreads] = useState<Thread[] | string>([]);
  const [replying, setReplying] = useState<number | null>(null);
  const [shut, setShut] = useState<ReadonlySet<string>>(new Set());
  const fold = (dir: string) => {
    const next = new Set(shut);
    if (!next.delete(dir)) next.add(dir);
    setShut(next);
  };
  const loadThreads = () => void src.threads?.().then((t) => setThreads(typeof t === "string" ? t : threadsOf(t.comments)));
  // Arugula #1789: all of it, or only what changed since your last review,
  // read to look at (no comments, threads or Viewed: its lines are another diff's).
  const [since, setSince] = useState(false);
  const live = !since;
  const load = () => {
    setRead(null);
    void src.files(since ? src.lastReview : undefined).then((r) => {
      setRead(r);
      // A short PR opens whole, but for what's viewed (Arugula #1789).
      if (typeof r !== "string" && r.files.length <= 3) setOpen(new Set(r.files.filter((f) => since || !isViewed(f, src.viewed)).map((f) => f.path)));
    });
    loadThreads();
  };
  useEffect(load, [since]);
  const scope = src.lastReview && (
    <div class="diff-note" data-files-scope>
      <Choice
        label="Which changes"
        options={[
          { id: "all", label: "All changes" },
          { id: "since", label: "Since your review" },
        ]}
        value={since ? "since" : "all"}
        onChange={(v) => setSince(v === "since")}
      />
    </div>
  );
  // Arugula #1789: j and k (the keymap's next and previous) move to the
  // next or previous file not yet viewed, in the order drawn, opening it.
  const box = useRef<HTMLElement>(null);
  const step = (by: 1 | -1) => {
    if (!read || typeof read === "string") return;
    const order = (byDir(read.files).length > 1 ? byDir(read.files).flatMap((g) => g.files) : read.files).filter((f) => !isViewed(f, src.viewed));
    if (!order.length) return;
    const here = (document.activeElement?.closest("[data-file]") as HTMLElement | null)?.dataset.file;
    const at = order.findIndex((f) => f.path === here);
    const to = order[at < 0 ? (by > 0 ? 0 : order.length - 1) : (at + by + order.length) % order.length]!;
    const dir = to.path.slice(0, Math.max(to.path.lastIndexOf("/"), 0));
    if (shut.has(dir)) setShut(new Set([...shut].filter((d) => d !== dir)));
    setOpen(new Set([...open, to.path]));
    requestAnimationFrame(() => {
      const head = box.current?.querySelector<HTMLElement>(`[data-file="${CSS.escape(to.path)}"] > .diff-file-head`);
      head?.focus();
      head?.scrollIntoView({ block: "start" });
    });
  };
  useBindings(src.keysWhen && read && typeof read !== "string" ? [{ ...control("forge.next-file"), when: src.keysWhen, run: () => step(1) }, { ...control("forge.prev-file"), when: src.keysWhen, run: () => step(-1) }] : [], [read, open, shut, src.viewed]);
  if (read === null) return <BlockLoading what="the changed files" />;
  if (typeof read === "string")
    return (
      <>
        {scope}
        <BlockError title="Can't read the changed files" detail={read} retry={load} inline />
      </>
    );
  if (!read.files.length)
    return (
      <>
        {scope}
        {since ? <EmptyState title="Nothing changed since your review." why="Its head has moved, but no file differs." /> : <EmptyState title="No files changed." why="The pull request changes nothing yet." />}
      </>
    );
  const toggle = (path: string) => {
    const next = new Set(open);
    if (!next.delete(path)) next.add(path);
    setOpen(next);
  };
  const sendReply = async (to: number) => {
    if (!text.trim() || !src.reply) return;
    setBusy(true);
    const ok = await src.reply(to, text);
    setBusy(false);
    if (ok) {
      setReplying(null);
      setText("");
      loadThreads();
    }
  };
  const all = typeof threads === "string" ? [] : threads;
  /** A thread, its replies and, for a person, Reply. */
  const thread = (t: Thread) => (
    <div key={t.root.id} class="pr-line-note pr-thread" data-thread={t.root.id} data-thread-outdated={t.root.line == null ? "" : undefined}>
      {[t.root, ...t.replies].map((c) => (
        <div key={c.id} class="pr-thread-comment" data-thread-comment={c.id}>
          <p class="m-meta">
            <b>{c.author ?? "someone"}</b>
          </p>
          <Markdown text={c.body} refs={null} />
        </div>
      ))}
      {replying === t.root.id ? (
        <div data-reply-box>
          <TextField label="Reply" value={text} onInput={setText} lines={3} autoFocus disabled={busy} data-reply-text />
          <div class="ws-actions">
            <Button kind="primary" disabled={busy || !text.trim()} onClick={() => void sendReply(t.root.id)} data-reply-send>
              Reply
            </Button>
            <Button onClick={() => setReplying(null)}>Cancel</Button>
          </div>
        </div>
      ) : (
        src.reply && (
          <button
            class="link"
            data-reply={t.root.id}
            onClick={() => {
              setReplying(t.root.id);
              setWriting(null);
              setText("");
            }}
          >
            Reply
          </button>
        )
      )}
    </div>
  );
  const send = async () => {
    if (!writing || !text.trim() || !src.add) return;
    setBusy(true);
    const ok = await src.add({ ...writing, body: text });
    setBusy(false);
    if (ok) {
      setWriting(null);
      setText("");
    }
  };
  /** One changed file: its row, and open, its hunks with their threads and comments. */
  const fileRow = (pf: PrFile, grouped: boolean) => {
    const f = { ...asDiff(pf), open: open.has(pf.path) };
    const mine = live ? src.pending.filter((p) => p.path === f.path) : [];
    const theirs = live ? all.filter((t) => t.root.path === f.path) : [];
    const outdated = theirs.filter((t) => t.root.line == null);
    const slash = f.path.lastIndexOf("/");
    const seen = live && isViewed(pf, src.viewed);
    // Viewed (Arugula #1789): marked, it folds; a push that changes it lets go.
    const mark = async (on: boolean) => {
      if (!src.view || !pf.sha || !(await src.view(pf.path, pf.sha, on))) return;
      const next = new Set(open);
      if (on) next.delete(pf.path);
      setOpen(next);
    };
    return (
      <div key={f.path} class={`diff-file${f.open ? " open" : ""}`} data-file={f.path} data-viewed={seen ? "" : undefined}>
        <button class="diff-file-head" aria-expanded={f.open} onClick={() => toggle(f.path)}>
          <span class={`diff-st st-${f.status}`} title={f.status}>
            {LETTER[f.status]}
          </span>
          <span class="diff-path">
            {/* lint-icons: text — a rename's arrow, between the old name and the new */}
            {f.old && <span class="dim">{f.old} → </span>}
            {!grouped && <span class="dim">{f.path.slice(0, slash + 1)}</span>}
            {f.path.slice(slash + 1)}
          </span>
          {theirs.length > 0 && <span class="dim" data-file-threads={theirs.length}>{`${theirs.length} thread${theirs.length === 1 ? "" : "s"}`}</span>}
          {mine.length > 0 && <span class="dim">{lineComments(mine.length)}</span>}
          {seen && <span class="dim">Viewed</span>}
          <span class="adds">+{f.add}</span>
          <span class="dels">−{f.del}</span>
        </button>
        {live && (f.open || seen) && src.view && pf.sha && (
          <div class="diff-file-acts">
            <button class="link" data-file-view={seen ? "off" : "on"} onClick={() => void mark(!seen)}>
              {seen ? "Not viewed" : "Mark viewed"}
            </button>
          </div>
        )}
        {f.open && (
          <Hunks
            f={f}
            can={false}
            gutter={
              src.add && live
                ? (l) =>
                    l[0] === "\\" || (f.status === "deleted" && l[0] !== "-")
                      ? undefined
                      : () => {
                          setWriting({ path: f.path, ...target(l) });
                          setReplying(null);
                          setText("");
                        }
                : undefined
            }
            after={(l) => {
              if (l[0] === "\\") return null;
              const at = target(l);
              const here = mine.filter((p) => p.side === at.side && p.line === at.line);
              const said = theirs.filter((t) => t.root.side === at.side && t.root.line === at.line);
              const box = writing && writing.path === f.path && writing.side === at.side && writing.line === at.line;
              if (!here.length && !box && !said.length) return null;
              return (
                <div>
                  {said.map(thread)}
                  {here.map((p) => (
                    <div key={p.id} class="pr-line-note" data-pending={p.id} data-pending-error={p.error ? "" : undefined}>
                      <Markdown text={p.body} refs={null} />
                      <p class="m-meta">
                        {p.error ? `Not sent: ${p.error}` : "Pending"}
                        {p.by ? `, by ${p.by}` : ""}
                        {src.drop && (
                          <>
                            {" · "}
                            <button class="link" data-pending-drop={p.id} onClick={() => void src.drop!(p.id)}>
                              Remove
                            </button>
                          </>
                        )}
                      </p>
                    </div>
                  ))}
                  {box && (
                    <div class="pr-line-note" data-line-box>
                      <TextField label={`Comment on line ${at.line}`} value={text} onInput={setText} lines={3} autoFocus disabled={busy} data-line-text />
                      <div class="ws-actions">
                        <Button kind="primary" disabled={busy || !text.trim()} onClick={() => void send()} data-line-save>
                          Add comment
                        </Button>
                        <Button onClick={() => setWriting(null)}>Cancel</Button>
                      </div>
                    </div>
                  )}
                </div>
              );
            }}
          />
        )}
        {f.open && outdated.length > 0 && (
          <div class="diff-note" data-file-outdated>
            <p class="m-meta">On lines a later push changed</p>
            {outdated.map(thread)}
          </div>
        )}
      </div>
    );
  };
  // Arugula #1789: grouped by directory, each folding, when it spans more than one.
  const groups = byDir(read.files);
  const viewedCount = live ? read.files.filter((f) => isViewed(f, src.viewed)).length : 0;
  return (
    <section class="pr-files" data-pr-files data-files-since={since ? "" : undefined} ref={box}>
      {scope}
      {viewedCount > 0 && <div class="diff-note" data-files-viewed>{`${viewedCount} of ${read.files.length} files viewed`}</div>}
      {groups.length > 1
        ? groups.map((g) => (
            <div key={g.dir} class="pr-dir" data-dir={g.dir}>
              <button class="diff-file-head" aria-expanded={!shut.has(g.dir)} onClick={() => fold(g.dir)} data-dir-head>
                <span class="diff-path dim">{g.dir ? `${g.dir}/` : "(top level)"}</span>
                <span class="dim">{`${g.files.length} file${g.files.length === 1 ? "" : "s"}`}</span>
                <span class="adds">+{g.add}</span>
                <span class="dels">−{g.del}</span>
              </button>
              {!shut.has(g.dir) && g.files.map((f) => fileRow(f, true))}
            </div>
          ))
        : read.files.map((f) => fileRow(f, false))}
      {read.truncated && <div class="diff-note">More files changed than are shown here.</div>}
      {typeof threads === "string" && <div class="diff-note" data-threads-error>{`Its review threads couldn't be read: ${threads}`}</div>}
    </section>
  );
}

const EVENTS: { id: ReviewEvent; label: string }[] = [
  { id: "comment", label: "Comment" },
  { id: "approve", label: "Approve" },
  { id: "request_changes", label: "Request changes" },
];

/** The one Review: pick Approve, Request changes or Comment, say something
 * (needed unless it approves or sends line comments), and Send. */
export function ReviewSheet({ initial, pending, go, close }: { initial: ReviewEvent; pending: number; go: (event: ReviewEvent, body: string) => Promise<void>; close: () => void }) {
  const [event, setEvent] = useState<ReviewEvent>(initial);
  const [body, setBody] = useState("");
  const [busy, setBusy] = useState(false);
  const needsText = event !== "approve" && !pending && !body.trim();
  const send = async () => {
    if (needsText) return;
    setBusy(true);
    await go(event, body);
    setBusy(false);
  };
  return (
    <Sheet title="Review" onClose={close}>
      <div class="forge-merge" data-review-sheet>
        <Choice label="Your review" options={EVENTS} value={event} onChange={setEvent} />
        <TextField label="Text" value={body} onInput={setBody} lines={4} placeholder={event === "approve" ? "optional" : pending ? "optional: your line comments go with it" : "what to change"} data-review-text />
        {pending > 0 && <p class="m-meta" data-review-pending>{`Sends ${lineComments(pending)} with it.`}</p>}
        <div class="ws-actions">
          <Button kind="primary" disabled={busy || needsText} onClick={() => void send()} data-review-send>
            Send review
          </Button>
          <Button onClick={close}>Cancel</Button>
        </div>
      </div>
    </Sheet>
  );
}
