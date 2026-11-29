// A GitHub issue opened as a pane on a place (Arugula #1613): its title,
// state, body and latest comments, read as a board's drawer reads a
// mirrored item (./card.tsx), with GitHub's page a click away. The pane
// names it `owner/repo#N`; the project's work finds its `fi_…`, which the
// content route takes. One it can't find, or can't read, is its link.

import { useEffect, useState } from "preact/hooks";
import type { BoardLiveState, ForgeText } from "../proto";
import { Markdown } from "../ui/markdown";
import { StateChip } from "../ui/state-chip";
import { day } from "../time";
import { boards } from "./store";
import { liveTone } from "./text";

/** The most comments the pane shows, as the drawer does. */
const PANE_COMMENTS = 3;

interface Read {
  title: string;
  state: string;
  body: string;
  comments: ForgeText[];
}

/** `owner/repo#N`'s parts, or null. */
export const issueRef = (ref: string) => {
  const m = /^([\w.-]+\/[\w.-]+)#(\d+)$/.exec(ref);
  return m ? { repo: m[1]!, number: Number(m[2]) } : null;
};

/** The issue: its project's work item, then its content. Null when it isn't there or can't be read. */
async function readIssue(project: string, ref: string, title: string): Promise<Read | null> {
  const want = issueRef(ref);
  if (!want) return null;
  // The pane's title is `#N Title`: its words find it among the project's work.
  const words = title.replace(/^#\d+\s*/, "").trim() || `#${want.number}`;
  const found = (await boards.work(project, words, 20)).items.find((i) => i.source === "github" && i.kind === "issue" && i.repo === want.repo && i.number === want.number);
  if (!found || found.pointer.kind !== "forge_item") return null;
  const c = await boards.content(found.pointer.id);
  return { title: found.title, state: found.state, body: c.body?.body ?? "", comments: c.comments.filter((t) => t.kind === "comment").slice(-PANE_COMMENTS) };
}

export function IssuePane({ project, item: at, title, href }: { project: string; item: string; title: string; href: string }) {
  const [read, setRead] = useState<Read | null | undefined>(undefined);
  useEffect(() => {
    let live = true;
    const again = () =>
      void readIssue(project, at, title).then(
        (r) => live && setRead(r),
        () => live && setRead((was) => was ?? null),
      );
    again();
    // Live as the board is: read again when the page comes back.
    const back = () => document.visibilityState === "visible" && again();
    document.addEventListener("visibilitychange", back);
    return () => ((live = false), document.removeEventListener("visibilitychange", back));
  }, [project, at]);
  const open = (
    <a class="k-button is-plain" href={href} target="_blank" rel="noreferrer" data-pane-open>
      {read ? "Open on GitHub" : `Open ${title}`}
    </a>
  );
  if (read === undefined) return <p class="m-meta board-pane-note">Loading…</p>;
  if (read === null) return <div class="board-pane-note">{open}</div>;
  return (
    <article class="board-pane-note board-drawer" data-issue-pane={at}>
      <strong data-issue-pane-title>{read.title}</strong>
      <div class="board-line">
        <StateChip tone={liveTone(read.state as BoardLiveState)} data-issue-pane-state={read.state}>
          {read.state}
        </StateChip>
        <span class="m-meta">{at}</span>
        {open}
      </div>
      {read.body.trim() && (
        <section data-issue-pane-body>
          <Markdown text={read.body} refs={null} />
        </section>
      )}
      {read.comments.length > 0 && (
        <section data-issue-pane-comments>
          <h3>Latest comments</h3>
          {read.comments.map((c, i) => (
            <div key={i} class="board-drawer-comment">
              <div class="dim">
                {c.author ?? ""} · {day(c.created_at)}
              </div>
              <Markdown text={c.body} refs={null} />
            </div>
          ))}
        </section>
      )}
    </article>
  );
}
