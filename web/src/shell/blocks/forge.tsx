// Forge blocks (M36): a pull request on the person's Forgejo, read by the
// daemon with their own `tea` login; on GitHub with their `gh` login (M38);
// or a GitLab merge request with their `glab` login (M39; anonymously and
// read-only when glab has none). M37: or an issue, with *Agent on this* (a
// worktree and branch for it, an agent there, the two in a tab, and the
// agent's PR joining them), the PRs that refer to it, and a new issue an
// agent drafted, shown once on its block with Send, Edit, Ask for changes
// and Discard (no card over it). What waits on
// you comes first (a
// review asked of you, red checks, changes asked for, a mention), then an
// agent's drafts, the checks, the reviews and the timeline. An agent's
// draft is answered on the card over the block (the daemon's ask): edit
// the text and Send, or Discard. Everything drawn comes from the daemon's
// state, so a shared session's viewers see the same, without the buttons.
// M172: on a repo linked in Arugula control the block is a pin (`s.pin`):
// the daemon reads the platform's mirror, not GitHub, and the block looks
// the same, less what the mirror doesn't keep (the description, comments'
// text), and says where it's read.

import { render, type ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Client } from "../client";
import type { CheckState, Draft, Event as ForgeEvent, ForgeState, PaneId, Pr, PrFiles, ReviewEvent, ReviewThreads } from "../../shared/proto";
import { gateWords, needsWords, yoursWords } from "./merge-gate";
import { mergeSays } from "./merge-says";
import { confirmed, HOLD_MS, RE_READ_MS, sentReview, withMyReview, type MyReview } from "./my-review";
import { Markdown } from "../../shared/ui/markdown";
import { askText } from "../../shared/ui/menu";
import { isNativeIssue, NativeIssueBlock, nativeIssueText, nativeIssueTitle, type NativeIssueState } from "./native-issue";
import { BlockError, BlockLoading } from "./block-states";
import { registerBlock, type BlockView } from "./view";
import { Time } from "../../shared/ui/time";
import { ago } from "../../shared/time";
import { ItemBlock, type ItemFact, type ItemSource, type ItemState, type ItemTab, type NextStep, type Reviewer as ItemReviewer } from "../../shared/ui/item-block";
import { Chip, StateChip } from "../../shared/ui/state-chip";
import { Bar } from "../../shared/ui/bar";
import { isPrState } from "../../shared/kit/pr-mark";
import { ExternalIcon, IssueIcon } from "../../shared/ui/icons";
import { Button } from "../../shared/kit/button";
import { CheckList } from "../../shared/kit/check-list";
import { ForgeRef } from "../../shared/kit/forge-ref";
import { Choice, TextField } from "../../shared/kit/field";
import { Mark, type State } from "../../shared/kit/state-mark";
import { Tabs } from "../../shared/kit/tabs";
import { Sheet } from "../../shared/kit/sheet";
import { useBindings, type Binding } from "../../shared/keys";
import { control } from "../../shared/controls";
import { WatchesOn } from "../../shared/watches-on";
import { lineComments, PrFilesTab, ReviewSheet, type ReviewSource } from "./pr-review";
import { Count } from "../../shared/ui/state-chip";

/** "Open pull request…": a link, OWNER/REPO#N, or N in `dir`'s repository,
 * beside `split` or in a new tab of `session`. */
export async function openPr(client: Client, where: { split?: PaneId; session?: number; dir?: string | null }) {
  const pr = await askText("Open a pull request", "", "a link, OWNER/REPO#N, N in this repository, or a project's iss_…");
  if (!pr?.trim()) return;
  const place = where.split !== undefined ? { split: where.split, from_pane: where.split } : { session: where.session !== undefined ? String(where.session) : undefined };
  await client.openBlock({ type: "forge", config: { pr: pr.trim(), dir: where.dir ?? undefined }, local: true, ...place }, "couldn't open the pull request");
}

/** "Open issue…": as `openPr`, for an issue. */
export async function openIssue(client: Client, where: { split?: PaneId; session?: number; dir?: string | null }) {
  const issue = await askText("Open an issue", "", "a link, OWNER/REPO#N, N in this repository, or a project's iss_…");
  if (!issue?.trim()) return;
  const place = where.split !== undefined ? { split: where.split, from_pane: where.split } : { session: where.session !== undefined ? String(where.session) : undefined };
  await client.openBlock({ type: "forge", config: { issue: issue.trim(), dir: where.dir ?? undefined }, local: true, ...place }, "couldn't open the issue");
}

const words = (s: string) => s.replace(/_/g, " ");

function eventLine(e: ForgeEvent): string {
  switch (e.kind) {
    case "commented":
      return "commented";
    case "review_comment":
      return "commented on the code";
    case "review_requested":
      return `asked ${e.target && "user" in e.target ? e.target.user : e.target && "team" in e.target ? e.target.team : "someone"} for a review`;
    case "pushed":
      return e.commits ? `pushed ${e.commits} commit${e.commits === 1 ? "" : "s"}${e.force ? " (forced)" : ""}` : "pushed";
    case "assigned": {
      const who = e.target && "user" in e.target ? e.target.user : e.target && "team" in e.target ? e.target.team : "";
      return `${e.what === "unassigned" ? "unassigned" : "assigned"} ${who}`.trim();
    }
    case "referenced":
      return e.what?.startsWith("#") ? `referenced it in ${e.what}` : "referenced it";
    case "other":
      return e.what ?? "did something";
    default:
      return words(e.kind);
  }
}

function draftWhat(d: Draft): string {
  if (d.method === "comment") return "a comment";
  if (d.method === "merge") return `a merge (${d.style ?? "merge"})`;
  if (d.method === "rerun_checks") return "a rerun of the checks";
  if (d.method !== "review") return "a review";
  return d.event === "approve" ? "an approval" : d.event === "request_changes" ? "a review asking for changes" : "a review";
}

/** A draft's text: a comment's or a review's (a merge or a rerun has none). */
const draftBody = (d: Draft) => ("body" in d ? d.body : undefined);

/** Where a body's `#N` goes: the repository's issues, on the forge's own
 * origin. GitLab numbers issues and merge requests apart, so it stays text. */
function refsOf(s: ForgeState): string | null {
  const url = (s.pr ?? s.issue)?.item.url;
  if (!url || s.provider === "gitlab") return null;
  try {
    return `${new URL(url).origin}/${s.repo}/issues/`;
  } catch {
    return null;
  }
}

/** A description longer than this is cut, with *Show all*. */
const LONG_BODY = 20000;

/** A forge body as Markdown. The description is drawn whole; the rest clamp
 * to eight lines (in CSS), with a toggle once they're taller than that. */
function Body({ text, s, description }: { text: string; s: ForgeState; description?: boolean }) {
  const [open, setOpen] = useState(false);
  const [over, setOver] = useState(false);
  const clip = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = clip.current;
    if (!el || description || open) return;
    const measure = () => setOver(el.scrollHeight > el.clientHeight + 1);
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => watch.disconnect();
  }, [text, open, description]);
  const cut = description && text.length > LONG_BODY;
  const toggle = description ? cut : over || open;
  return (
    <div class={description ? "forge-body forge-desc" : "forge-body"}>
      <div ref={clip} class={description || open ? undefined : over ? "forge-clamp cut" : "forge-clamp"}>
        <Markdown text={cut && !open ? text.slice(0, LONG_BODY) : text} refs={refsOf(s)} />
      </div>
      {toggle && (
        <button class="forge-more" onClick={() => setOpen(!open)}>
          {open ? "Show less" : "Show all"}
        </button>
      )}
    </div>
  );
}

/** The newest first, with a run of pushes by one person as one entry. A
 * force-push stays its own: it rewrote what the others pushed. */
function tidy(events: ForgeEvent[]): ForgeEvent[] {
  const out: ForgeEvent[] = [];
  for (const e of [...events].reverse()) {
    const last = out[out.length - 1];
    if (last && e.kind === "pushed" && last.kind === "pushed" && !e.force && !last.force && e.actor === last.actor) {
      out[out.length - 1] = { ...last, commits: (last.commits ?? 1) + (e.commits ?? 1), at: Math.max(last.at, e.at) };
    } else out.push(e);
  }
  return out;
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

const BLOCKED = "The forge won't merge it yet, though it has no conflicts: on GitHub, branch protection; on GitLab, approvals, unresolved discussions and the like.";



/** How each forge merges, as the daemon names them, with a word each. */
const MERGE_STYLES: Record<string, [string, string][]> = {
  github: [["merge", "Merge commit"], ["squash", "Squash"], ["rebase", "Rebase"]],
  gitlab: [["merge", "Merge commit"], ["squash", "Squash"]],
  forgejo: [["merge", "Merge commit"], ["squash", "Squash"], ["rebase", "Rebase"], ["rebase-merge", "Rebase, then a merge commit"], ["fast-forward-only", "Fast-forward only"]],
};

/** The ways to merge to offer: the forge's, less those the repository
 * doesn't allow when it says (UI audit #196). Not asked yet (`allowed`
 * undefined) it's the forge's default alone, never every method (#427);
 * asked and unanswered (empty: the forge won't say, or the login can only
 * read) it's all of them, as the forge enforces them anyway. */
function mergeStyles(provider: string, allowed: string[] | undefined): [string, string][] {
  const all = MERGE_STYLES[provider] ?? MERGE_STYLES.forgejo;
  if (!allowed) return all.slice(0, 1);
  const ok = all.filter(([v]) => allowed.includes(v));
  return ok.length ? ok : all;
}

/** A method in the confirm button's words: "Confirm squash". */
const MERGE_WORDS: Record<string, string> = { "rebase-merge": "rebase and merge", "fast-forward-only": "fast-forward" };
const mergeWord = (style: string) => MERGE_WORDS[style] ?? style;


/** M37: an issue, the agent on it, and a new issue's draft. */
function IssueBlock({ client, id, s }: { client: Client; id: PaneId; s: ForgeState }) {
  const [busy, setBusy] = useState<string | null>(null);
  useSaid(client, s);
  const session = client.sessionOfTab(client.tabOfPane(id)?.id ?? -1) ?? null;
  const role = client.role(session);
  const mayWrite = role !== "viewer";
  const mayOwn = role === "owner";
  const call = async (method: string, args: unknown, failure: string) => {
    setBusy(method);
    const ok = await client.api(`/api/blocks/${id}/call/${method}`, args, failure);
    setBusy(null);
    return ok;
  };
  const refresh = () => void call("refresh", {}, "couldn't read the issue");
  const comment = async () => {
    const body = await askText("Comment", "", "markdown");
    if (body?.trim()) await call("comment", { body }, "couldn't comment");
  };
  const agentOn = async (ask: boolean) => {
    let extra: string | null = "";
    if (ask) {
      extra = await askText("Agent on this", "", "anything to add to its prompt");
      if (extra === null) return;
    }
    await call("agent", { prompt_extra: extra || undefined }, "couldn't start an agent on it");
  };
  const openPrBlock = (n: number) =>
    void client.openBlock({ type: "forge", config: { repo: s.repo, number: n, kind: "pr", dir: s.dir ?? undefined, api: s.api ?? undefined, login: s.login ?? undefined }, split: id, from_pane: id, local: true }, "couldn't open the pull request");

  const issueOpen = s.issue?.item.state === "open";
  useBindings(mayWrite && issueOpen && !(s.number === 0 && s.new) ? [{ ...control("forge.comment"), when: inBlock(id), run: () => void comment() }] : [], [id, mayWrite, issueOpen]);
  if (s.number === 0 && s.new) return <NewIssueBlock client={client} id={id} s={s} />;
  if (s.loading && !s.updated_ms) {
    return (
      <div class="review ws forge">
        <BlockLoading what="the issue" />
      </div>
    );
  }
  const issue = s.issue;
  const it = issue?.item;
  const l = s.link;
  const linked = [...(issue?.linked ?? [])];
  if (l?.pr && !linked.some((x) => x.number === l.pr)) linked.push({ number: l.pr, title: `from ${l.branch}`, state: "open", url: l.pr_url ?? "", head: l.branch });
  const open = it?.state === "open";
  const waiting = open ? s.drafts.filter((d) => d.status === "waiting") : [];
  // The agent on it, asking: its pane's reason is the question (#409).
  const asking = open && l ? client.state?.panes.find((p) => p.id === l.block)?.reason : null;
  const question = asking?.kind === "ask" || asking?.kind === "input" ? asking : null;
  const asks = open ? s.wants.filter((w) => w.kind !== "done") : [];
  // One strip, the first that applies: the agent's question, a draft of
  // yours, then what the forge says waits on you. None once it's closed.
  const next: NextStep | null = question
    ? {
        tone: "warn",
        text: `${l!.agent} asks: ${question.headline}`,
        actions: mayWrite && (
          <Button kind="primary" data-agent-answer onClick={() => client.focusPane(l!.block)}>
            Answer
          </Button>
        ),
      }
    : waiting.length > 0
      ? { tone: "warn", text: waiting.length === 1 ? "Your draft is waiting" : `${waiting.length} drafts of yours are waiting` }
      : asks.length > 0
        ? { tone: "warn", text: asks[0].why }
        : null;
  const failed = !!it && s.error;
  return (
    <div class="review ws forge" data-forge-block={id} data-forge-kind="issue">
      {!it && (
        <Bar sub class="review-bar">
          <span class="review-path" title={s.repo}>
            <span class="dim forge-ref">
              #{s.number} {s.repo}
            </span>
          </span>
        </Bar>
      )}
      <div class="review-body">
        {s.error && (
          <BlockError data-forge-error title="Can't read this issue" detail={s.error} retry={mayWrite ? refresh : undefined} inline={!!issue}>
            {mayOwn && s.logins.length > 0 && (
              <div class="ws-actions" data-forge-logins>
                {s.logins.map((x) => (
                  <Button key={x.name} onClick={() => void call("login", { name: x.name }, "couldn't use that login")}>
                    Use login {x.name} ({x.url})
                  </Button>
                ))}
              </div>
            )}
          </BlockError>
        )}
        {issue && it && (
          <ItemBlock
            kind="issue"
            number={s.number}
            title={it.title}
            state={it.state === "open" ? "open" : "closed"}
            source={issueSource(s, !!failed)}
            refreshTitle={s.updated_ms ? `Read ${ago(s.updated_ms)}` : "Read it again"}
            onRefresh={mayWrite && busy === null ? refresh : undefined}
            href={it.url}
            next={next}
            facts={[
              ...(it.labels.length ? [{ kind: "labels" as const, labels: it.labels }] : []),
              ...(it.assignees.length ? [{ kind: "assignees" as const, people: it.assignees }] : []),
              { kind: "comments" as const, count: it.comments },
            ]}
            body={it.body.trim() ? <Body text={it.body} s={s} description /> : undefined}
            tabs={[
              {
                id: "activity",
                label: "Activity",
                count: issue.events.length + linked.length,
                content: (
                  <IssueActivity
                    s={s}
                    events={issue.events}
                    linked={linked}
                    drafts={open}
                    onOpen={mayOwn ? openPrBlock : undefined}
                  />
                ),
              },
              ...(l
                ? [
                    {
                      id: "agents",
                      label: "Agents",
                      count: 1,
                      tone: question ? ("warn" as const) : undefined,
                      content: (
                        <div class="forge-row" data-agent-link={l.block}>
                          <b>{l.agent}</b> in %{l.block}, on <code>{l.branch}</code> from <code>{l.base}</code>{" "}
                          <span class="dim">
                            <Time at={l.at_ms} />
                          </span>
                          <div class="dim">{l.worktree}</div>
                          <div>
                            {l.pr ? (
                              <span data-agent-pr={l.pr}>
                                PR <b>#{l.pr}</b>
                                {l.pr_block !== undefined && <span class="dim"> (beside it, %{l.pr_block})</span>}
                              </span>
                            ) : (
                              <span class="dim" data-agent-pr-waiting title={`Its pull request shows up here when it opens one from ${l.branch}.`}>
                                no pull request yet
                              </span>
                            )}
                          </div>
                        </div>
                      ),
                    },
                  ]
                : []),
            ]}
            footer={
              <>
                {!l && open && mayOwn && (
                  <>
                    <Button kind="primary" data-agent-on disabled={busy !== null} title={`A worktree and branch i${s.number}-… from the default branch, Claude Code there with the issue, both in a tab.`} onClick={() => void agentOn(false)}>
                      {busy === "agent" ? "Starting…" : "Agent on this"}
                    </Button>
                    <Button disabled={busy !== null} onClick={() => void agentOn(true)}>
                      With instructions…
                    </Button>
                  </>
                )}
                {mayWrite && open && (
                  <Button keys="c" onClick={() => void comment()}>
                    Comment
                  </Button>
                )}
              </>
            }
          />
        )}
      </div>
    </div>
  );
}

/** Where an issue is read, as the header's source icon: the forge's, a dot
 * while the block follows it, and in the tooltip who it acts as and how
 * it's read (what the old polls line said). */
function issueSource(s: ForgeState, failed: boolean): ItemSource {
  const how = s.pin
    ? `read through Arugula cloud${s.pin.stale ? ", can't reach it now: as it said last" : ""}`
    : s.live === "webhook"
      ? `live (${s.live_via === "github-app" ? "GitHub App" : "webhook"})`
      : s.live
        ? "polling"
        : "";
  const as = s.pin ? `as ${s.me ?? "?"}` : s.login ? `as ${s.me ?? "?"} (${s.login})` : "";
  return {
    kind: s.provider === "github" || s.provider === "gitlab" ? s.provider : "forgejo",
    live: failed ? null : s.watching ? "following" : "paused",
    title: [s.provider, as, how, s.live_why, s.pin?.stale].filter(Boolean).join(" · "),
  };
}

/** The Activity tab: the pull requests that refer to it, an agent's drafts
 * (while it's open), then what happened, newest first. */
function IssueActivity({ s, events, linked, drafts, onOpen }: { s: ForgeState; events: ForgeEvent[]; linked: NonNullable<ForgeState["issue"]>["linked"]; drafts: boolean; onOpen?: (n: number) => void }) {
  const settled = drafts ? s.drafts : [];
  if (!events.length && !linked.length && !settled.length) return <p class="dim">Nothing yet.</p>;
  return (
    <div data-forge-timeline>
      {linked.map((x) => (
        <div key={x.number} class="forge-row forge-linked" data-linked={x.number}>
          <ForgeRef of={{ kind: "pr", state: isPrState(x.state) ? x.state : "open" }} id={`#${x.number}`} title={x.title} href={x.url || undefined} />
          {onOpen && (
            <Button class="forge-open-pr" onClick={() => onOpen(x.number)}>
              Open here
            </Button>
          )}
        </div>
      ))}
      {settled.map((d) => (
        <div key={d.id} class={`forge-draft ${d.status}`} data-draft={d.id} data-draft-status={d.status}>
          <b>{d.by.replace(/^mcp:/, "")}</b> drafted {draftWhat(d)} <span class="dim"><Time at={d.at_ms} /></span>
          {d.status === "sent" && <Chip kind="tag">sent by {d.settled_by}</Chip>}
          {d.status === "dropped" && <Chip kind="tag">discarded by {d.settled_by}</Chip>}
          {d.error && <Chip kind="tag" tone="danger">{d.error}</Chip>}
          {draftBody(d) && <Body text={draftBody(d)!} s={s} />}
        </div>
      ))}
      {tidy(events).map((e) => (
        <div key={e.id} class="forge-row forge-event">
          <Time class="dim" at={e.at} /> <b>{e.actor ?? "someone"}</b> {eventLine(e)}
          {e.body && <Body text={e.body} s={s} />}
        </div>
      ))}
    </div>
  );
}

/** A new issue: an agent's draft, shown once, with every action in the
 * footer (the card the daemon raises is a line for the swarm and the phone).
 * Send it as it is or edited in place, ask the agent for changes, or discard it.
 * A person's own goes out at once. */
function NewIssueBlock({ client, id, s }: { client: Client; id: PaneId; s: ForgeState }) {
  const n = s.new!;
  const [mode, setMode] = useState<"view" | "edit" | "ask">("view");
  const [title, setTitle] = useState(n.title);
  const [body, setBody] = useState(n.body);
  const [preview, setPreview] = useState(false);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const session = client.sessionOfTab(client.tabOfPane(id)?.id ?? -1) ?? null;
  const mayWrite = client.role(session) !== "viewer";
  const agent = n.by.replace(/^mcp:/, "");
  const waiting = n.status === "waiting" && n.agent;
  const revising = waiting && !!n.asked && n.asked.revised_ms === undefined;
  const call = async (method: string, args: unknown, failure: string) => {
    setBusy(method);
    const ok = await client.api(`/api/blocks/${id}/call/${method}`, args, failure);
    setBusy(null);
    return ok;
  };
  const edit = () => {
    setTitle(n.title);
    setBody(n.body);
    setPreview(false);
    setMode("edit");
  };
  const send = () => {
    const content = mode === "edit" ? { title: title.trim() || n.title, body } : {};
    void call("answer", { id: "new", content }, "couldn't send the issue").then((ok) => ok && setMode("view"));
  };
  const revise = () => {
    if (!note.trim()) return;
    void call("revise", { note: note.trim() }, `couldn't ask ${agent} for changes`).then((ok) => {
      if (!ok) return;
      setNote("");
      setMode("view");
    });
  };
  const drop = () => void call("drop", {}, "couldn't discard the draft").then((ok) => ok && setMode("view"));
  const as = s.me && s.login ? `as ${s.me} on ${s.login}` : "with your forge login";
  // Its state as an issue's mark and word: a draft is grey, as GitHub's.
  const word = !waiting ? (n.status === "waiting" ? "Opening" : n.status === "dropped" ? "Discarded" : "Open") : revising ? "Revising" : "Draft";

  let foot: ComponentChildren = null;
  if (waiting && mayWrite) {
    if (mode === "edit") {
      foot = (
        <>
          <Button kind="primary" data-new-send disabled={busy !== null || !title.trim()} onClick={send}>
            {busy === "answer" ? "Sending…" : "Send"}
          </Button>
          <Button onClick={() => setMode("view")}>Cancel</Button>
        </>
      );
    } else if (mode === "ask") {
      foot = (
        <>
          <Button kind="primary" data-new-revise disabled={busy !== null || !note.trim()} onClick={revise}>
            {busy === "revise" ? "Sending…" : `Send to ${agent}`}
          </Button>
          <Button onClick={() => setMode("view")}>Cancel</Button>
        </>
      );
    } else {
      foot = (
        <>
          <Button kind="primary" data-new-send disabled={busy !== null || revising} onClick={send}>
            {busy === "answer" ? "Sending…" : n.error ? "Try again" : "Send"}
          </Button>
          <Button data-new-edit disabled={busy !== null || revising} onClick={edit}>
            Edit
          </Button>
          {n.pane !== undefined && (
            <Button data-new-ask disabled={busy !== null || revising} onClick={() => setMode("ask")}>
              Ask for changes…
            </Button>
          )}
          <Button kind="danger" class="forge-drop" data-new-drop disabled={busy !== null} onClick={drop}>
            Discard
          </Button>
        </>
      );
    }
  }

  return (
    <div class="review ws forge" data-forge-block={id} data-forge-new={n.status} data-new-mode={mode} data-new-revising={revising || undefined}>
      <div class="review-body">
        <section class="item-block forge-new" data-item-block="issue">
          <header class="item-head" data-item-head>
            <span class="item-issue" data-state={word.toLowerCase()} data-item-pill>
              <IssueIcon />
              {word}
            </span>
            <span class="item-number m-id">{s.repo}</span>
            <span class="item-title">New issue</span>
          </header>
          {revising && n.asked && (
            <Line mark="working" data-new-asked note={n.asked.note}>
              <b>{n.asked.by}</b> asked for changes <Time at={n.asked.at_ms} />. {agent} is revising it; the new draft replaces this one here.
            </Line>
          )}
          {waiting && !revising && n.asked?.revised_ms !== undefined && (
            <Line mark="done" data-new-revised note={`“${n.asked.note}”`}>
              {agent} revised it after {n.asked.by}'s note <Time at={n.asked.revised_ms} />
            </Line>
          )}
          {n.status === "dropped" && (
            <Line mark="idle" data-new-dropped>
              Discarded by {n.settled_by ?? "someone"}
            </Line>
          )}
          {n.error && <Line mark="failing">Sending failed: {n.error}. The draft is unchanged, so you can try again.</Line>}
          {s.error && <Line mark="failing">{s.error}</Line>}
          {mode === "edit" ? (
            <div class="forge-new-edit">
              <TextField label="Title" value={title} onInput={setTitle} data-new-title />
              <Tabs label="Text" current={preview ? "preview" : "write"} onPick={(t) => setPreview(t === "preview")} tabs={[{ id: "write", title: "Write" }, { id: "preview", title: "Preview" }]} />
              {preview ? (
                <div class="forge-new-text" role="tabpanel" aria-label="Preview">
                  <Markdown text={body} refs={null} />
                </div>
              ) : (
                <textarea class="forge-new-body" data-new-body aria-label="Text" value={body} onInput={(e) => setBody((e.currentTarget as HTMLTextAreaElement).value)} />
              )}
            </div>
          ) : (
            <div class={n.status === "dropped" ? "forge-new-text dropped" : "forge-new-text"}>
              <p class="forge-new-who m-meta">
                {n.agent ? (
                  <>
                    <b>{agent}</b> drafted it <Time at={n.at_ms} />
                  </>
                ) : (
                  <>opening it as {n.by || "you"}…</>
                )}
              </p>
              <h2 class="forge-new-title">{n.title}</h2>
              {n.body.trim() ? <Body text={n.body} s={s} description /> : <p class="dim">No text.</p>}
            </div>
          )}
          {mode === "ask" && (
            <div onKeyDown={(e) => (e.metaKey || e.ctrlKey) && e.key === "Enter" && revise()}>
              <TextField label={`What should ${agent} change?`} lines={3} value={note} onInput={setNote} autoFocus placeholder="Say what's wrong or missing. It goes to the agent, not the issue." data-new-note />
            </div>
          )}
          {foot && (
            <footer class="item-foot forge-new-foot" data-item-foot>
              {foot}
              <span class="forge-as m-meta">{as}</span>
            </footer>
          )}
        </section>
      </div>
    </div>
  );
}

/** A line about the draft, as the item block's next step draws one: its
 * state's mark, the words, and the note it quotes under them. */
function Line({ mark, note, children, ...data }: { mark: State; note?: string; children: ComponentChildren; [data: `data-${string}`]: unknown }) {
  return (
    <div class="item-next forge-new-line" data-mark={mark} {...data}>
      <Mark state={mark} />
      <span class="item-next-text">
        {children}
        {note && <span class="forge-new-note">{note}</span>}
      </span>
    </div>
  );
}

/** An agent's drafts on the block: waiting, then the newest settled. */
function Drafts({ s }: { s: ForgeState }) {
  const waiting = s.drafts.filter((d) => d.status === "waiting");
  const settled = s.drafts.filter((d) => d.status !== "waiting").slice(-5).reverse();
  return (
    <section data-forge-drafts>
      <h4>Drafts</h4>
      {[...waiting, ...settled].map((d) => (
        <div key={d.id} class={`forge-draft ${d.status}`} data-draft={d.id} data-draft-status={d.status}>
          <div>
            <b>{d.by.replace(/^mcp:/, "")}</b> drafted {draftWhat(d)} <span class="dim"><Time at={d.at_ms} /></span>
            {d.status === "sent" && (
              <Chip kind="tag">
                sent by {d.settled_by}
                {d.url && (
                  <>
                    {" "}
                    <a href={d.url} target="_blank" rel="noopener">
                      <ExternalIcon size="xs" />
                    </a>
                  </>
                )}
              </Chip>
            )}
            {d.status === "dropped" && <Chip kind="tag">discarded by {d.settled_by}</Chip>}
            {d.error && <Chip kind="tag" tone="danger">{d.error}</Chip>}
          </div>
          {draftBody(d) && <Body text={draftBody(d)!} s={s} />}
        </div>
      ))}
    </section>
  );
}

/** What a write just did (the block's `said`), once, as a toast (Arugula
 * #2370): every page drawing the block hears it, not what it said before
 * the page drew it. */
function useSaid(client: Client, s: ForgeState | null) {
  const last = useRef<string | null | undefined>(undefined);
  const said = s?.said ?? null;
  useEffect(() => {
    if (!s) return;
    // After this render: the toast redraws the block (`draw` is a client
    // subscriber), and a render from inside its effects draws it twice.
    if (last.current !== undefined && said && said !== last.current) {
      const text = `#${s.number}: ${said}`;
      setTimeout(() => client.toast(text, true));
    }
    last.current = said;
  }, [said, !!s]);
}

function ForgeBlock({ client, id, s }: { client: Client; id: PaneId; s: ForgeState | null }) {
  if (s?.kind === "issue") return <IssueBlock client={client} id={id} s={s} />;
  return <PrBlock client={client} id={id} s={s} />;
}

function PrBlock({ client, id, s: read }: { client: Client; id: PaneId; s: ForgeState | null }) {
  const [busy, setBusy] = useState<string | null>(null);
  useSaid(client, read);
  // Arugula #2369: the review you sent, drawn until a read has it.
  const [sent, setSent] = useState<MyReview | null>(null);
  useEffect(() => {
    if (sent && confirmed(read, sent)) setSent(null);
  }, [read, sent]);
  // Read again soon, so the block comes to the forge's truth, and let it
  // go unconfirmed after HOLD_MS.
  useEffect(() => {
    if (!sent) return;
    const again = setTimeout(() => void client.request("POST", `/api/blocks/${id}/call/refresh`, {}).catch(() => {}), RE_READ_MS);
    const drop = setTimeout(() => setSent(null), Math.max(0, sent.at + HOLD_MS - Date.now()));
    return () => {
      clearTimeout(again);
      clearTimeout(drop);
    };
  }, [sent]);
  const s = withMyReview(read, sent);
  const session = client.sessionOfTab(client.tabOfPane(id)?.id ?? -1) ?? null;
  const role = client.role(session);
  // Writes are the owner's and editors' (they go out with the owner's
  // login, naming who sent them); the clone and the login are the owner's.
  const mayWrite = role !== "viewer" && !s?.read_only;
  const mayOwn = role === "owner";
  const call = async (method: string, args: unknown, failure: string) => {
    setBusy(method);
    const ok = await client.api(`/api/blocks/${id}/call/${method}`, args, failure);
    setBusy(null);
    return ok;
  };
  const comment = async () => {
    const body = await askText("Comment", "", "markdown");
    if (body?.trim()) await call("comment", { body }, "couldn't comment");
  };
  const pending = s?.pending ?? [];
  // One Review (#1800): a sheet with its three choices, sending the line
  // comments held for it. The strip's Approve and Request changes, for a
  // review asked of you, open it with theirs.
  const [reviewing, setReviewing] = useState<ReviewEvent | null>(null);
  const sendIt = async (event: ReviewEvent, body?: string) => {
    const mine = sentReview(read, event);
    const ok = await call("review", { event, body }, "couldn't review");
    if (ok) setSent(mine);
    return ok;
  };
  const review = async (event: ReviewEvent) => {
    if (event !== "approve") return setReviewing(event);
    await sendIt(event);
  };
  const sendReview = async (event: ReviewEvent, body: string) => {
    if (await sendIt(event, body.trim() || undefined)) setReviewing(null);
  };
  const files: ReviewSource = {
    files: async (since) => {
      try {
        const res = await client.request("POST", `/api/blocks/${id}/call/files`, since ? { since } : {});
        const j = await res.json<PrFiles & { error?: string }>();
        return res.ok ? j : (j.error ?? `couldn't read them (${res.status})`);
      } catch {
        return "couldn't reach the daemon";
      }
    },
    pending,
    add: mayWrite ? (c) => client.api(`/api/blocks/${id}/call/line_comment`, c, "couldn't hold that comment") : undefined,
    drop: mayWrite ? (pid) => client.api(`/api/blocks/${id}/call/unpend`, { id: pid }, "couldn't remove that comment") : undefined,
    // Arugula #1789: the threads already on it, and a person's Reply.
    threads: async () => {
      try {
        const res = await client.request("POST", `/api/blocks/${id}/call/threads`, {});
        const j = await res.json<ReviewThreads & { error?: string }>();
        return res.ok ? j : (j.error ?? `couldn't read them (${res.status})`);
      } catch {
        return "couldn't reach the daemon";
      }
    },
    reply: mayWrite ? (to, body) => client.api(`/api/blocks/${id}/call/reply`, { to, body }, "couldn't send the reply") : undefined,
    viewed: s?.viewed ?? [],
    view: mayWrite ? (path, sha, on) => client.api(`/api/blocks/${id}/call/viewed`, { path, sha, on }, "couldn't mark it") : undefined,
    keysWhen: inBlock(id),
    lastReview: lastReviewed(s),
  };
  // UI audit #178, #196, #427, Arugula #1629: Merge opens a sheet of the
  // ways the repository allows; picking one doesn't merge, its Confirm
  // (or ↵) does. Escape or a click outside puts it away.
  const [merging, setMerging] = useState(false);
  const merge = () => setMerging(true);
  const confirmMerge = async (style: string) => {
    setMerging(false);
    await call("merge", { style }, "couldn't merge");
  };
  const refresh = () => void call("refresh", {}, "couldn't read the pull request");
  const viewer = role === "viewer";
  // Its keys, while focus is in it (Arugula #1629): a, x answer a review
  // asked of you; c comments; M merges.
  const prOpen = s?.pr?.item.state === "open";
  const queued = !!s?.pr?.item.queued;
  const reviewAsked = !!s?.wants.some((w) => w.kind === "review");
  const may = mayWrite && prOpen && busy === null;
  const keys: Binding[] = may
    ? [
        { ...control("forge.comment"), when: inBlock(id), run: () => void comment() },
        ...(reviewAsked ? [{ ...control("forge.approve"), when: inBlock(id), run: () => void review("approve") }, { ...control("forge.changes"), when: inBlock(id), run: () => void review("request_changes") }] : []),
        ...(queued ? [] : [{ ...control("forge.merge"), when: inBlock(id), run: merge }]),
      ]
    : [];
  useBindings(keys, [id, may, reviewAsked, queued]);

  if (!s || (s.loading && !s.updated_ms)) {
    return (
      <div class="review ws forge">
        <BlockLoading what="the pull request" />
      </div>
    );
  }
  const pr = s.pr;
  const it = pr?.item;
  const open = it?.state === "open";
  // Queued while it's in the merge queue (#878): still open, so everything
  // an open PR offers stays.
  const state: ItemState | null = it ? (open && it.draft ? "draft" : open && it.queued ? "queued" : it.state) : null;
  // Never a want after the end: a merged or closed PR has no strip, and the
  // drafts for it are dropped.
  const waiting = open ? s.drafts.filter((d) => d.status === "waiting") : [];
  const canComment = mayWrite && open;
  const next = pr && it && open ? nextStep(s, pr, mayWrite, busy, { review, call, merge, waiting, focus: (pane) => client.focusPane(pane) }) : null;
  // Merge is offered once: the strip's, when it's ready, else the footer's.
  const stripMerges = next?.tone === "ok";
  const source: ItemSource = {
    kind: s.provider,
    live: s.error ? null : s.watching ? "following" : "paused",
    title: sourceTitle(s),
  };
  return (
    <div class="review ws forge" data-forge-block={id}>
      {s.rate?.backoff && (
        <p class="dim ws-note" data-forge-rate>
          {s.rate.backoff}
        </p>
      )}
      {s.error && (
        <BlockError data-forge-error title="Can't read this pull request" detail={s.error} retry={viewer ? undefined : refresh} inline={!!pr}>
          {mayOwn && s.logins.length > 0 && (
            <div class="ws-actions" data-forge-logins>
              {s.logins.map((l) => (
                <Button key={l.name} onClick={() => void call("login", { name: l.name }, "couldn't use that login")}>
                  Use login {l.name} ({l.url})
                </Button>
              ))}
            </div>
          )}
        </BlockError>
      )}
      {s.read_only && (
        <p class="dim ws-note" data-forge-read-only>
          {s.read_only}
        </p>
      )}
      {pr && it && state && (
        <div class="review-body">
          <ItemBlock
            kind="pr"
            number={s.number}
            title={it.title}
            state={state}
            source={source}
            refreshTitle={`Read ${ago(s.updated_ms)}`}
            onRefresh={viewer || busy !== null ? undefined : refresh}
            href={it.url}
            next={next}
            facts={prFacts(s, pr)}
            body={it.body.trim() ? <Body text={it.body} s={s} description /> : undefined}
            tabs={prTabs(s, pr, open, waiting, files)}
            footer={
              (canComment || mayOwn) && (
                <>
                  {canComment && (
                    <Button keys="c" onClick={() => void comment()}>
                      Comment
                    </Button>
                  )}
                  {canComment && (
                    <Button data-review onClick={() => setReviewing("comment")} title={pending.length ? `${lineComments(pending.length)} go with it` : undefined}>
                      Review
                      {pending.length > 0 && (
                        <Count for="you" class="count-after" data-review-count>
                          {pending.length}
                        </Count>
                      )}
                    </Button>
                  )}
                  {canComment && !stripMerges && !it.queued && (
                    <Button keys="M" data-merge-anyway={s.hold ? "" : undefined} onClick={merge}>
                      {s.hold ? "Merge anyway…" : "Merge…"}
                    </Button>
                  )}
                  {mayOwn && (
                    <Button data-forge-diff disabled={busy !== null} onClick={() => void call("diff", {}, "couldn't show the changes")}>
                      Diff
                    </Button>
                  )}
                  {mayOwn && (
                    <Button data-forge-checkout disabled={busy !== null} onClick={() => void call("checkout", {}, "couldn't check it out")}>
                      Checkout
                    </Button>
                  )}
                  {mayOwn && s.provider !== "github" && !s.read_only && (
                    <Button data-forge-live disabled={busy !== null} title="A webhook on the repository, straight to this daemon" onClick={() => void call("live", { on: !s.hook }, "couldn't change live updates")}>
                      {s.hook ? "Stop live updates" : "Live updates"}
                    </Button>
                  )}
                </>
              )
            }
          />
          {/* Agents waiting on it (Arugula #1036): only a PR the mirror has, read as you from control. */}
          {s.pin?.kind === "pr" && <WatchesOn path={`/api/forge/items/${encodeURIComponent(s.pin.global_id)}/watches`} />}
        </div>
      )}
      {merging && <MergeSheet s={s} go={confirmMerge} close={() => setMerging(false)} />}
      {reviewing && <ReviewSheet initial={reviewing} pending={pending.length} go={sendReview} close={() => setReviewing(null)} />}
    </div>
  );
}

/** Whether focus is in this block, for its keys. */
/** The commit of the reader's last review of the PR, when the head has
 * moved on since (Arugula #1789): what "Since your review" compares from. */
function lastReviewed(s: ForgeState | null): string | undefined {
  const me = s?.me?.toLowerCase();
  const pr = s?.pr;
  if (!me || !pr) return undefined;
  const mine = pr.reviews.filter((r) => r.author?.toLowerCase() === me && r.commit).sort((a, b) => (a.at ?? 0) - (b.at ?? 0));
  const commit = mine.at(-1)?.commit ?? undefined;
  return commit && commit !== pr.item.head.sha ? commit : undefined;
}

const inBlock = (id: PaneId) => () => !!document.activeElement?.closest(`[data-forge-block="${id}"]`);

/** Merge's sheet (#427, Arugula #1629): the ways the repository allows,
 * the first picked; only Confirm (or ↵) merges. A held PR says who holds
 * it and why, above. */
function MergeSheet({ s, go, close }: { s: ForgeState; go: (style: string) => Promise<void>; close: () => void }) {
  const styles = mergeStyles(s.provider, s.merge_styles);
  const [picked, setPicked] = useState<string | null>(null);
  const style = picked && styles.some(([v]) => v === picked) ? picked : styles[0]![0];
  const queue = s.merge_queue === true;
  const base = s.pr?.item.base.branch || "its base";
  return (
    <Sheet title={`Merge #${s.number}`} onClose={close}>
      <div
        class="forge-merge"
        data-merge-sheet
        onKeyDown={(e) => {
          if (e.key !== "Enter" || (e.target as HTMLElement).closest("[data-merge-cancel]")) return;
          e.preventDefault();
          void go(style);
        }}
      >
        {s.hold && (
          <p class="forge-merge-held" data-merge-held>
            <Mark state="waits" /> Held by {s.hold.by}: {s.hold.reason}
          </p>
        )}
        {/* Arugula #1789: a branch with a merge queue merges it the queue's way: no method to pick. */}
        {!queue && <Choice label="How to merge" options={styles.map(([id, label]) => ({ id, label }))} value={style} onChange={setPicked} />}
        {!queue && !s.merge_styles && <p class="m-meta forge-merge-note">Checking the repository's methods…</p>}
        <p class="m-meta forge-merge-note" data-merge-says>
          {mergeSays(base, s.merge_queue, s.provider === "github", mergeWord(style))}
        </p>
        <div class="k-row-actions">
          <Button kind="primary" keys="↵" data-merge-confirm onClick={() => void go(style)}>
            {queue ? "Add to the merge queue" : `Confirm ${mergeWord(style)}`}
          </Button>
          <Button data-merge-cancel onClick={close}>
            Cancel
          </Button>
        </div>
      </div>
    </Sheet>
  );
}

/** The tooltip on the source icon: where it is, who you act as, how it's
 * followed and read (it replaces the meta line's "as …" and the polls line). */
function sourceTitle(s: ForgeState): string {
  const gitlab = s.provider === "gitlab";
  const as = s.pin
    ? `as ${s.me ?? "?"} on GitHub`
    : s.login
      ? `as ${s.me ?? "?"} (${gitlab ? s.login.replace(/^glab:/, "glab, ") : s.provider === "github" ? `gh on ${s.login}` : `tea login ${s.login}`})`
      : s.read_only
        ? "anonymously, read-only"
        : "";
  const live = s.live ? (s.live === "webhook" ? `live (${s.live_via === "github-app" ? "GitHub App" : "webhook"})` : "polling") : "";
  const read = s.pin
    ? `read through Arugula cloud${s.pin.stale ? ", can't reach it now: as it said last" : ""}`
    : `${plural(s.polls, "poll")}, ${plural(s.reads, "full read")}`;
  return [`${s.repo}`, as, read, live, s.pin?.stale ?? s.live_why ?? ""].filter(Boolean).join("\n");
}

const FAILED: CheckState[] = ["failure"];
const RUNNING: CheckState[] = ["queued", "running"];

/** The one thing to do next, the first that applies: conflicts, a check
 * failed, your review asked for, a draft of yours waiting, held by the agent
 * (#495), ready to merge. None for anything but an open PR. */
function nextStep(
  s: ForgeState,
  pr: Pr,
  mayWrite: boolean,
  busy: string | null,
  on: { review: (e: "approve" | "request_changes") => Promise<void>; call: (m: string, a: unknown, f: string) => Promise<unknown>; merge: () => void; waiting: Draft[]; focus: (pane: PaneId) => void },
): NextStep | null {
  const it = pr.item;
  if (it.mergeable === false) return { tone: "danger", text: `Conflicts with ${it.base.branch}` };
  if (s.wants.some((w) => w.kind === "failed")) {
    const failed = pr.checks.filter((c) => FAILED.includes(c.state));
    const text = failed.length === 0 ? "Checks failed" : failed.length === 1 ? `${failed[0].name} failed` : `${failed[0].name} and ${failed.length - 1} more failed`;
    return {
      tone: "danger",
      text,
      actions: (
        <>
          {s.rerun?.api && mayWrite && (
            <Button kind="primary" data-rerun disabled={busy !== null} title={s.rerun.note} onClick={() => void on.call("rerun_checks", {}, "couldn't rerun the checks")}>
              {busy === "rerun_checks" ? "Rerunning…" : "Rerun"}
            </Button>
          )}
          {s.rerun?.url && (
            <a class="k-button is-plain" href={s.rerun.url} target="_blank" rel="noopener" title={s.rerun.note} data-rerun-link>
              Open run <ExternalIcon size="xs" />
            </a>
          )}
        </>
      ),
    };
  }
  // Arugula #1789: what the reviews still need, and whether yours counts.
  const needs = s.gate ? needsWords(s.gate) : null;
  const yours = s.gate?.decision === "review_required" ? yoursWords(s.gate.yours) : null;
  if (s.wants.some((w) => w.kind === "review")) {
    return {
      tone: "warn",
      text: needs ? `Your review is asked for. ${needs}${yours ? `; ${yours}` : ""}` : "Your review is asked for",
      actions: mayWrite && (
        <>
          <Button kind="primary" keys="a" data-approve-review disabled={busy !== null} onClick={() => void on.review("approve")}>
            {busy === "review" ? "Approving…" : "Approve"}
          </Button>
          <Button keys="x" disabled={busy !== null} onClick={() => void on.review("request_changes")}>
            Request changes
          </Button>
        </>
      ),
    };
  }
  // The draft's own card, over the block, holds Send and Discard: a second
  // Send here sits under it.
  const [draft] = on.waiting;
  if (draft) {
    const more = on.waiting.length - 1;
    return { tone: "warn", text: `Your ${draftKind(draft)} draft${more > 0 ? ` and ${more} more` : ""}` };
  }
  // The agent that opened it isn't ready for the merge. Merge anyway… in the
  // footer still goes ahead, with the reason.
  if (s.hold) {
    const { hold } = s;
    return {
      tone: "info",
      mark: "waits",
      text: `Held by ${hold.by}: ${hold.reason}`,
      actions: (
        <Button data-hold-pane onClick={() => on.focus(hold.pane)}>
          Go to {hold.by}
        </Button>
      ),
    };
  }
  // In the merge queue (#878): it merges when its group passes, so no Merge.
  if (it.queued) return { tone: "info", mark: "working", text: "In the merge queue: it merges when its group passes" };
  // Arugula #1789: why GitHub won't merge it yet, in its words.
  const gated = !it.draft && s.gate && gateWords(s.gate, it.base.branch);
  if (gated && (it.blocked || s.gate!.state === "behind" || s.gate!.decision === "changes_requested")) return { tone: "info", mark: "waits", text: gated };
  const settled = !it.draft && it.mergeable === true && !it.blocked && !pr.checks.some((c) => [...FAILED, ...RUNNING].includes(c.state));
  if (settled && mayWrite) {
    return {
      tone: "ok",
      text: "Ready to merge",
      actions: (
        <Button kind="primary" keys="M" data-merge disabled={busy !== null} onClick={on.merge}>
          Merge…
        </Button>
      ),
    };
  }
  return null;
}

const draftKind = (d: Draft) => (d.method === "rerun_checks" ? "rerun" : d.method === "live" ? "live updates" : d.method);

/** The facts, in the Doc's order: the branch, checks, reviews, mergeable,
 * labels, comments. A merged or closed PR has no mergeable (the forge no
 * longer says). */
function prFacts(s: ForgeState, pr: Pr): ItemFact[] {
  const it = pr.item;
  const count = (states: CheckState[]) => pr.checks.filter((c) => states.includes(c.state)).length;
  const people = new Map<string, ItemReviewer>();
  for (const r of pr.reviews) {
    const state = r.state === "approved" ? "approved" : r.state === "changes_requested" ? "changes" : r.state === "commented" ? "commented" : null;
    if (state && r.author) people.set(r.author, { name: r.author, state, stale: r.stale });
  }
  for (const r of it.requested) {
    const name = "user" in r ? r.user : r.team;
    if (!people.has(name)) people.set(name, { name, state: "asked" });
  }
  const facts: ItemFact[] = [
    { kind: "branch", from: `${it.head.repo && it.head.repo !== s.repo ? `${it.head.repo}:` : ""}${it.head.branch}`, to: it.base.branch },
    { kind: "checks", ok: count(["success"]), pending: count(RUNNING), failed: count(FAILED) },
    { kind: "reviewers", people: [...people.values()] },
  ];
  if (it.state === "open") {
    // null is the forge still working it out
    facts.push(
      it.blocked
        ? { kind: "mergeable", state: "blocked", reason: (s.gate && gateWords(s.gate, it.base.branch)) || BLOCKED }
        : { kind: "mergeable", state: it.mergeable === null ? "checking" : it.mergeable ? "clean" : "conflicts" },
    );
  } else if (it.state === "merged") {
    facts.push({ kind: "text", text: it.merged_by ? `merged by ${it.merged_by}` : "merged", title: it.merged_at ? new Date(it.merged_at).toLocaleString() : undefined });
  }
  if (it.labels.length) facts.push({ kind: "labels", labels: it.labels });
  facts.push({ kind: "comments", count: it.comments });
  return facts;
}

/** Checks · Reviews · Activity: the side columns, as tabs. An empty one isn't
 * drawn; a failing one is red, a running one yellow. */
function prTabs(s: ForgeState, pr: Pr, open: boolean, waiting: Draft[], files: ReviewSource): ItemTab[] {
  const tabs: ItemTab[] = [];
  // #1800: what it changes, commented on line by line while it's open.
  tabs.push({
    id: "files",
    label: "Files",
    count: files.pending.length || undefined,
    tone: files.pending.length ? "warn" : undefined,
    content: <PrFilesTab src={open ? files : { ...files, add: undefined, drop: undefined }} />,
  });
  const failing = pr.checks.some((c) => FAILED.includes(c.state));
  const running = pr.checks.some((c) => RUNNING.includes(c.state));
  if (pr.checks.length > 0) {
    tabs.push({
      id: "checks",
      label: "Checks",
      count: pr.checks.length,
      tone: failing ? "danger" : running ? "warn" : undefined,
      content: (
        <section data-forge-checks>
          <CheckList checks={pr.checks.map((c) => ({ name: c.name, state: c.state, url: c.url, description: c.description, optional: c.allow_failure }))} />
        </section>
      ),
    });
  }
  if (pr.reviews.length > 0) {
    tabs.push({
      id: "reviews",
      label: "Reviews",
      count: pr.reviews.length,
      tone: pr.reviews.some((r) => r.state === "changes_requested" && !r.stale) ? "danger" : undefined,
      content: (
        <section data-forge-reviews>
          {pr.reviews.map((r) => (
            <div key={r.id} class="forge-row" data-review={r.state} title={r.stale ? "older commit" : undefined} style={r.stale ? { opacity: 0.6 } : undefined}>
              <b>{r.author ?? "a team"}</b> <StateChip tone={r.state === "changes_requested" ? "danger" : r.state === "approved" ? "ok" : null}>{words(r.state)}</StateChip>
              {r.body && <Body text={r.body} s={s} />}
            </div>
          ))}
        </section>
      ),
    });
  }
  const events = tidy(pr.events);
  // The drafts of a merged or closed PR are dropped, settled or not.
  const drafts = open && s.drafts.length > 0;
  if (events.length > 0 || drafts) {
    tabs.push({
      id: "activity",
      label: "Activity",
      count: events.length,
      tone: waiting.length > 0 ? "warn" : undefined,
      content: (
        <>
          {drafts && <Drafts s={s} />}
          <section data-forge-timeline>
            {events.map((e) => (
              <div key={e.id} class="forge-row forge-event">
                <Time class="dim" at={e.at} /> <b>{e.actor ?? "someone"}</b> {eventLine(e)}
                {e.body && <Body text={e.body} s={s} />}
              </div>
            ))}
          </section>
        </>
      ),
    });
  }
  // An open PR leads with what needs doing (its checks), its Files after;
  // one opened to review, or asking your review, leads with its Files
  // (Arugula #1789); a merged or closed one has nothing left to act on: its
  // Activity first.
  if (open && (s.review || s.wants.some((w) => w.kind === "review"))) return tabs;
  if (open) return [...tabs.slice(1), tabs[0]!];
  return [...tabs.filter((x) => x.id === "activity"), ...tabs.filter((x) => x.id !== "activity")];
}

function plain(s: ForgeState | null): string {
  if (!s) return "";
  const it = s.pr?.item ?? s.issue?.item;
  const lines = [`${s.repo}#${s.number} ${it?.title ?? ""}`.trim()];
  if (s.error) lines.push(s.error);
  for (const w of s.wants) lines.push(w.kind === "done" ? `done: ${w.why}` : `waiting on you: ${w.why}`);
  for (const d of s.drafts) lines.push(`draft ${d.id} ${d.status}: ${draftBody(d) ?? d.method}`);
  for (const c of s.pr?.checks ?? []) lines.push(`${c.state} ${c.name}`);
  for (const r of s.pr?.reviews ?? []) lines.push(`${r.author ?? "?"} ${r.state}`);
  if (s.link) lines.push(`agent %${s.link.block} on ${s.link.branch}${s.link.pr ? `, PR #${s.link.pr}` : ""}`);
  if (s.number === 0 && s.new) lines.push(`new issue (${s.new.status}): ${s.new.title}`);
  return lines.join("\n");
}

registerBlock("forge", (client, id): BlockView => {
  const host = document.createElement("div");
  host.className = "block block-forge";
  // M203: a project's own issue is a forge block too, drawn by the
  // platform page's issue view.
  let state: ForgeState | NativeIssueState | null = null;
  const draw = () => render(isNativeIssue(state) ? <NativeIssueBlock client={client} block={id} s={state} refresh={() => void client.api(`/api/blocks/${id}/call/refresh`, {})} /> : <ForgeBlock client={client} id={id} s={state} />, host);
  draw();
  const off = client.subscribe(draw);
  return {
    host,
    setVisible: (v) => (host.style.display = v ? "" : "none"),
    update: (s) => {
      state = s as ForgeState | NativeIssueState;
      draw();
    },
    title: () =>
      isNativeIssue(state)
        ? nativeIssueTitle(state)
        : state?.number === 0
          ? `${state.repo} new issue`
          : state?.number
            ? `#${state.number} ${(state.pr?.item ?? state.issue?.item)?.title ?? state.repo}`
            : `${state?.repo ?? (state?.kind === "issue" ? "issue" : "pull request")}#${state?.number ?? ""}`,
    text: () => (isNativeIssue(state) ? nativeIssueText(state) : plain(state)),
    focus: () => host.querySelector<HTMLElement>("button")?.focus({ preventScroll: true }),
    dispose: () => {
      off();
      render(null, host);
      host.remove();
    },
  };
});
