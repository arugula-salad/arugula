// A pull request opened as a pane on a place (Arugula #1629): the same
// item block a Machines tab draws, compact, read from Arugula cloud's
// mirror (the item, its checks, its description), so a PR looks the same
// on the Overview, a board and a machine. The pane names it
// `owner/repo#N`; the board passes its `fi_…`, else the project's work
// finds it. Comment goes out as you: a draft, sent with your GitHub (this
// browser's authorization). Merging from here waits on cloud (a merge
// draft); until then, Merge is GitHub's. One it can't find is its link.
// Review (Arugula #1800) opens it as a forge block on your machine, whose
// Files tab comments on lines; it reviews in place once cloud can (#1808).
// It opens on its Files, beside its row's agent when a board knows one on
// your machine, else alone: a coworker's PR has none (Arugula #1789).

import { useContext, useEffect, useState } from "preact/hooks";
import type { DraftSent, ForgeDraft } from "../proto";
import { CheckList, type Check } from "../kit/check-list";
import { Button } from "../kit/button";
import { ItemBlock, type ItemFact, type ItemState, type NextStep } from "../ui/item-block";
import { Markdown } from "../ui/markdown";
import { askText } from "../ui/menu";
import { platformFetch } from "../maintenance";
import { boards, type ForgeChecks } from "./store";
import { issueRef } from "./issue-pane";
import { usePlatformApi } from "../platform-api";
import { openReview, ReviewHere } from "../review-open";

/** `GET /api/forge/items/{id}`: what the pane reads of control-wire's `ForgeItem` (not generated yet). */
export interface ForgeItemRead {
  id: string;
  repo?: string | null;
  number: number;
  kind: string;
  state: string;
  title: string;
  labels: string[];
  reviewers: string[];
  draft: boolean;
  merge_state?: string | null;
  head_ref?: string | null;
  base_ref?: string | null;
  url?: string | null;
  queued?: boolean;
}

interface Read {
  item: ForgeItemRead;
  checks: Check[];
  body: string;
  comments: number;
}

/** A check run as the mirror says it, in the forge block's words. */
function checkOf(c: ForgeChecks["checks"][number]): Check {
  const state = c.status !== "completed" ? (c.status === "queued" || c.status === "pending" ? "queued" : "running") : c.conclusion === "timed_out" || c.conclusion === "startup_failure" ? "failure" : (c.conclusion ?? "neutral");
  return { name: c.name, state, url: c.url };
}

async function readPr(project: string, ref: string, title: string, id: string | undefined): Promise<Read | null> {
  let fi = id?.startsWith("fi_") ? id : ref.startsWith("fi_") ? ref : undefined;
  if (!fi) {
    const want = issueRef(ref);
    if (!want) return null;
    // The pane's title is `#N Title`: its words find it among the project's work.
    const words = title.replace(/^#\d+\s*/, "").trim() || `#${want.number}`;
    const found = (await boards.work(project, words, 20)).items.find((i) => i.kind === "pr" && i.repo === want.repo && i.number === want.number);
    if (!found || found.pointer.kind !== "forge_item") return null;
    fi = found.pointer.id;
  }
  const [item, checks, content] = await Promise.all([boards.item(fi), boards.checks(fi).catch(() => null), boards.content(fi).catch(() => null)]);
  return { item, checks: checks?.checks.map(checkOf) ?? [], body: content?.body?.body ?? "", comments: content?.comments.filter((t) => t.kind === "comment").length ?? 0 };
}

/** Comment as the reader (M168/M205): the draft, then its send; GitHub's
 * authorization in this browser comes back to this page. */
async function commentAsMe(repo: string, number: number, body: string): Promise<string> {
  const post = async <T,>(path: string, b: unknown): Promise<T> => {
    const res = await platformFetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b), credentials: "same-origin" });
    const j = (await res.json().catch(() => ({}))) as T & { error?: string };
    if (!res.ok) throw new Error(j.error ?? `HTTP ${res.status}`);
    return j;
  };
  const made = await post<{ draft: ForgeDraft }>("/api/forge/drafts", { repo, number, kind: "comment", body });
  const sent = await post<DraftSent>(`/api/forge/drafts/${encodeURIComponent(made.draft.id)}/send`, { via: "browser", back: location.pathname + location.search });
  if (sent.authorize) {
    location.assign(sent.authorize);
    return "Asking GitHub…";
  }
  return sent.machine ? `Sent from ${sent.machine}` : "Sent to GitHub as you";
}

const stateOf = (i: ForgeItemRead): ItemState => (i.state === "merged" ? "merged" : i.state === "closed" ? "closed" : i.draft ? "draft" : i.queued ? "queued" : "open");

function nextOf(r: Read, href: string): NextStep | null {
  const i = r.item;
  if (i.state !== "open" || i.queued) return i.queued ? { tone: "info", mark: "working", text: "In the merge queue: it merges when its group passes" } : null;
  if (i.merge_state === "dirty") return { tone: "danger", text: `Conflicts with ${i.base_ref ?? "its base"}` };
  const failed = r.checks.filter((c) => c.state === "failure" || c.state === "cancelled");
  if (failed.length) return { tone: "danger", text: failed.length === 1 ? `${failed[0]!.name} failed` : `${failed[0]!.name} and ${failed.length - 1} more failed` };
  const running = r.checks.some((c) => c.state === "running" || c.state === "queued");
  if (!i.draft && !running && i.merge_state === "clean")
    return {
      tone: "ok",
      text: "Ready to merge",
      actions: (
        <a class="k-button is-plain" href={href} target="_blank" rel="noreferrer" data-pr-pane-merge>
          Merge on GitHub
        </a>
      ),
    };
  return null;
}

export function PrPane({ project, item: at, title, id, agent }: { project: string; item: string; title: string; /** Its `fi_…`, when the place knows it (a board's open PR). */ id?: string; /** Its row's agent block, when a board knows one (Arugula #1789). */ agent?: { machine: string; pane: number } }) {
  const api = usePlatformApi();
  const here = useContext(ReviewHere);
  const [read, setRead] = useState<Read | null | undefined>(undefined);
  const [said, setSaid] = useState<string | null>(null);
  const [n, setN] = useState(0);
  useEffect(() => {
    let live = true;
    const again = () =>
      void readPr(project, at, title, id).then(
        (r) => live && setRead(r),
        () => live && setRead((was) => was ?? null),
      );
    again();
    // Live as the board is: read again when the page comes back.
    const back = () => document.visibilityState === "visible" && again();
    document.addEventListener("visibilitychange", back);
    return () => ((live = false), document.removeEventListener("visibilitychange", back));
  }, [project, at, id, n]);
  // `owner/repo#N`, else what the mirror says (a board's PR may name only `#N`).
  const named = issueRef(at);
  const ref = named ?? (read?.item.repo ? { repo: read.item.repo, number: read.item.number } : null);
  const href = read?.item.url ?? (ref ? `https://github.com/${ref.repo}/pull/${ref.number}` : undefined);
  if (read === undefined) return <p class="m-meta board-pane-note">Loading…</p>;
  if (read === null || !ref)
    return (
      <div class="board-pane-note">
        {href ? (
          <a class="k-button is-plain" href={href} target="_blank" rel="noreferrer" data-pane-open>
            Open {title}
          </a>
        ) : (
          <p class="m-meta">{at}</p>
        )}
      </div>
    );
  const i = read.item;
  const ok = read.checks.filter((c) => c.state === "success").length;
  const failed = read.checks.filter((c) => c.state === "failure" || c.state === "cancelled").length;
  const facts: ItemFact[] = [
    ...(i.head_ref && i.base_ref ? [{ kind: "branch" as const, from: i.head_ref, to: i.base_ref }] : []),
    { kind: "checks", ok, failed, pending: read.checks.length - ok - failed },
    { kind: "reviewers", people: i.reviewers.map((name) => ({ name, state: "asked" as const })) },
    ...(i.state === "open" && i.merge_state ? [{ kind: "mergeable" as const, state: i.merge_state === "dirty" ? ("conflicts" as const) : i.merge_state === "clean" ? ("clean" as const) : i.merge_state === "blocked" ? ("blocked" as const) : ("checking" as const) }] : []),
    { kind: "labels", labels: i.labels },
    { kind: "comments", count: read.comments },
  ];
  const comment = async () => {
    const body = await askText("Comment", "", "markdown");
    if (!body?.trim()) return;
    setSaid("Sending…");
    setSaid(await commentAsMe(ref.repo, ref.number, body).catch((e: Error) => `Not sent: ${e.message}`));
  };
  const review = async () => {
    setSaid("Opening it on your machine…");
    try {
      await openReview(api, `${ref.repo}#${ref.number}`, agent, here);
      setSaid(null);
    } catch (e) {
      setSaid(`Not opened: ${(e as Error).message}`);
    }
  };
  return (
    <div class="board-pr-pane" data-pr-pane={i.id}>
      <ItemBlock
        kind="pr"
        number={i.number}
        title={i.title}
        state={stateOf(i)}
        source={{ kind: "github", live: null, title: `${ref.repo}\nread through Arugula cloud` }}
        refreshTitle="Read it again"
        onRefresh={() => setN(n + 1)}
        href={href}
        next={nextOf(read, href!)}
        facts={facts}
        body={read.body.trim() ? <Markdown text={read.body} refs={null} /> : undefined}
        tabs={read.checks.length ? [{ id: "checks", label: "Checks", count: read.checks.length, tone: failed ? "danger" : undefined, content: <CheckList checks={read.checks} /> }] : undefined}
        footer={
          i.state === "open" ? (
            <>
              <Button onClick={() => void comment()} data-pr-pane-comment>
                Comment
              </Button>
              {api.openForge && (
                <Button onClick={() => void review()} title="Open it on your machine to comment on its lines and review it" data-pr-pane-review>
                  Review
                </Button>
              )}
              {said && (
                <span class="m-meta" role="status" data-pr-pane-said>
                  {said}
                </span>
              )}
            </>
          ) : undefined
        }
      />
    </div>
  );
}
