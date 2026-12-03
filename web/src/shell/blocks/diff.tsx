// Diff blocks (M11): what changed in a git repository on the block's
// machine, read-only. A file list with +/− first; a file opens to its
// unified hunks (highlighted with the follow view's languages and colours),
// and tapping a line opens a file block there. Everything drawn comes from
// the daemon's state, so a shared session's viewers see the same; only
// editors open files and change what's open. Opened from a chant workspace
// member (#619), each hunk also says which decision and run made it, and a
// run's agent pane opens from there while it's open.

import { render, type ComponentChildren } from "preact";
import { Fragment } from "preact";
import { useEffect, useMemo, useState } from "preact/hooks";
import type { Client } from "../client";
import type { PaneId } from "../../shared/proto";
import { registerBlock, type BlockView } from "./view";
import { askText } from "../../shared/ui/menu";
import { BlockError, BlockLoading, EmptyState } from "./block-states";
import type { Span } from "./code";
import { clientTarget, openInEditor } from "../open-in-editor";
import { openEditor } from "./editor";
import { Chip } from "../../shared/ui/state-chip";
import { Bar } from "../../shared/ui/bar";
import { IconButton, ReloadIcon } from "../../shared/ui/icons";

export type Line = [" " | "+" | "-" | "\\", number, number, string];

/** What made a hunk's added lines, by chant's `graph --intent` (#619). */
export interface HunkWhy {
  uncommitted: number;
  committed: number;
  commits: { sha: string; subject: string | null }[];
  runs: { id: string; agent: string | null; harness: string | null; model: string | null; pane?: PaneId }[];
  decisions: { id: string; title: string | null; state: string | null; relevance: string }[];
  holder?: { name: string; item: string; pane?: PaneId };
}

export interface DiffFile {
  path: string;
  old?: string;
  status: "modified" | "added" | "deleted" | "renamed" | "untracked" | "mode";
  add: number;
  del: number;
  binary?: boolean;
  big?: boolean;
  open?: boolean;
  hunks?: { at: string; lines: Line[]; why?: HunkWhy }[];
  /** #619: while its why is read, or why it couldn't be. */
  why?: { reading?: boolean; error?: string };
}

export interface DiffState {
  repo: string | null;
  name: string | null;
  rev_a: string | null;
  rev_b: string | null;
  against: string;
  files: DiffFile[];
  add: number;
  del: number;
  truncated: boolean;
  loading: boolean;
  error: string | null;
  watching: boolean;
  updated_ms: number;
  /** #619: against the default branch's merge base (a member's Changes),
   * so another base can be picked; the branch HEAD is on when that base is
   * HEAD itself; the base picked instead. */
  base?: boolean;
  on_default?: string | null;
  picked?: string | null;
}

/** Bases offered in place of the merge base (#619). */
const BASES: [string, string][] = [
  ["", "since the branch point"],
  ["HEAD~1", "the last commit"],
  ["HEAD~3", "the last 3 commits"],
  ["HEAD~10", "the last 10 commits"],
];
const OTHER_BASE = "\u0000other";

/** What changed where `from` runs (its repository, on its machine), in a
 * diff block beside it. */
export function openChanges(client: Client, from: PaneId) {
  void client.openBlock({ type: "diff", config: {}, from_pane: from, split: from }, "couldn't show the changes");
}

/** The file block each diff block last opened, to point it elsewhere
 * rather than open another. */
const lastFile = new Map<PaneId, PaneId>();

/** A file at a line, beside the diff block `from`, on its machine. */
export async function openFile(client: Client, from: PaneId, path: string, line: number | null) {
  const prev = lastFile.get(from);
  if (prev !== undefined && client.info(prev)?.type === "file") {
    if (await client.api(`/api/blocks/${prev}/call/open`, { path, line }, "couldn't open that file")) {
      client.setActive(prev);
      return;
    }
  }
  const block = await client.openBlock({ type: "file", config: { path, line }, from_pane: from, split: from }, "couldn't open that file");
  if (block !== null) lastFile.set(from, block);
}

/** Open in editor (#1731) from a review block, the diff's or a file's: the
 * file at its line in the nvim of the block's tab or VS Code, as the Editor
 * preference says. */
export function editFile(client: Client, from: PaneId, path: string, line: number | null) {
  void openInEditor(clientTarget(client, from, () => openEditor(client, from, path, line), path, line));
}

/** A file's first added line (else its first shown), for Open in editor. */
function firstChanged(f: DiffFile): number | null {
  const lines = f.hunks?.flatMap((h) => h.lines) ?? [];
  const at = lines.find((l) => l[0] === "+") ?? lines.find((l) => l[0] === " ");
  return at && at[2] > 0 ? at[2] : null;
}

const LETTER: Record<DiffFile["status"], string> = { modified: "M", added: "A", deleted: "D", renamed: "R", untracked: "?", mode: "m" };

let highlighter: Promise<typeof import("./code")> | null = null;

/** The follow view's chunk, for highlighting (loaded once, when a file is
 * first opened). */
function useCode() {
  const [mod, setMod] = useState<typeof import("./code") | null>(null);
  useEffect(() => {
    highlighter ??= import("./code");
    let live = true;
    void highlighter.then((m) => live && setMod(m));
    return () => {
      live = false;
    };
  }, []);
  return mod;
}

/** How a decision bears on a hunk, in words (chant's relevance). */
const BEARS: Record<string, string> = {
  carried: "carried out by the change that made these lines",
  path: "constrains this file",
  member: "constrains the member",
  contract: "constrains it through a contract",
  issue: "constrains it through an issue",
  related: "related",
};

/** #619: what made a hunk: its decision, its run (a tap opens the agent
 * pane that made it, while that's open), or that it isn't committed yet
 * and who holds the member's lease. */
function Why({ w, show }: { w: HunkWhy; show?: (pane: PaneId) => void }) {
  const pane = (p: PaneId | undefined) => (p !== undefined && show ? () => show(p) : undefined);
  return (
    <div class="diff-why" data-why>
      {w.decisions.map((d) => (
        <span key={d.id} class="diff-why-dec" data-decision={d.id} title={`${d.state ?? "?"}: ${BEARS[d.relevance] ?? d.relevance}`}>
          <b>{d.id}</b> {d.title}
        </span>
      ))}
      {!w.decisions.length && <span class="dim">No decision covers these lines.</span>}
      {w.runs.map((r) => {
        const go = pane(r.pane);
        const what = [r.agent, r.harness].filter(Boolean).join(", ");
        const label = `Run ${r.id}${what ? ` (${what})` : ""}`;
        const title = [r.model, w.commits.map((c) => `${c.sha} ${c.subject ?? ""}`.trim()).join("\n")].filter(Boolean).join("\n");
        return go ? (
          <button key={r.id} class="diff-why-run" data-run={r.id} title={`${title}\nOpen the agent that made it`.trim()} onClick={go}>
            {label}
          </button>
        ) : (
          <span key={r.id} class="diff-why-run" data-run={r.id} title={title}>
            {label}
          </span>
        );
      })}
      {w.committed > 0 && !w.runs.length && (
        <span class="dim" title={w.commits.map((c) => c.subject ?? "").join("\n")}>
          {w.commits.map((c) => c.sha).join(", ")}, no agent run
        </span>
      )}
      {w.uncommitted > 0 && (
        <span class="diff-why-wip" data-uncommitted={w.uncommitted}>
          {w.committed > 0 ? `${w.uncommitted} not committed yet` : "Not committed yet"}
          {w.holder ? (
            <>
              {"; "}
              {pane(w.holder.pane) ? (
                <button class="diff-why-run" data-holder={w.holder.name} title="Open the agent that holds it" onClick={pane(w.holder.pane)}>
                  {w.holder.name}
                </button>
              ) : (
                <b data-holder={w.holder.name}>{w.holder.name}</b>
              )}{" "}
              holds the lease on {w.holder.item}
            </>
          ) : (
            "; nobody holds a lease on it"
          )}
        </span>
      )}
    </div>
  );
}

/** A file's hunks. #1800: `gutter` puts a "+" on each line it answers for
 * (a PR's Files tab comments on it), and `after` draws under a line (its
 * comments). */
export function Hunks({
  f,
  can,
  open,
  show,
  gutter,
  after,
}: {
  f: DiffFile;
  can: boolean;
  open?: (line: number) => void;
  show?: (pane: PaneId) => void;
  gutter?: (l: Line) => (() => void) | undefined;
  after?: (l: Line) => ComponentChildren;
}) {
  const code = useCode();
  const lit = useMemo(() => (code && f.hunks ? f.hunks.map((h) => code.highlightLines(f.path, h.lines.map((l) => l[3]))) : null), [code, f.hunks, f.path]);
  if (f.binary) return <div class="diff-note">Binary file</div>;
  if (f.big) return <div class="diff-note">{open ? "Too big to show here: open the file." : "Too big to show here."}</div>;
  if (!f.hunks?.length) return <div class="diff-note">{f.status === "mode" ? "Only its mode changed." : "No changes to show."}</div>;
  const gone = f.status === "deleted";
  return (
    <div class="diff-hunks">
      {f.why?.reading && <div class="diff-note">Reading which decision and run made these lines…</div>}
      {f.why?.error && <div class="diff-note">Can't say which decision and run made these lines: {f.why.error}</div>}
      {f.hunks.map((h, i) => (
        <div class="diff-hunk" key={`${i}:${h.at}`}>
          <div class="diff-at">{h.at}</div>
          {h.why && <Why w={h.why} show={show} />}
          {h.lines.map((l, j) => {
            const [k, o, n, text] = l;
            const spans: Span[] | undefined = lit?.[i]?.[j] ?? undefined;
            const kind = k === "+" ? "add" : k === "-" ? "del" : k === "\\" ? "eol" : "ctx";
            const at = k === "\\" ? null : n;
            const go = can && open && !gone && at !== null ? () => open(at) : undefined;
            const add = gutter?.(l);
            const below = after?.(l);
            return (
              <Fragment key={j}>
                <div class={`dl ${kind}${go ? " go" : ""}`} data-line={at ?? undefined} onClick={go} title={go ? `Open ${f.path} at line ${at}` : undefined}>
                  {gutter &&
                    (add ? (
                      // lint-icons: text — the diff's "+" gutter, as GitHub's
                      <button type="button" class="dl-add" data-line-add={`${k === "-" ? "L" : "R"}${k === "-" ? o : n}`} aria-label={`Comment on line ${k === "-" ? o : n}`} onClick={add}>
                        +
                      </button>
                    ) : (
                      <span class="dl-add" />
                    ))}
                  <span class="ln">{k === "+" || k === "\\" ? "" : o}</span>
                  <span class="ln">{k === "-" || k === "\\" ? "" : n}</span>
                  <span class="mk">{k === "\\" ? "" : k}</span>
                  <span class="code">{spans ? spans.map(([t, c], x) => (c ? <span key={x} class={c}>{t}</span> : t)) : text}</span>
                </div>
                {below}
              </Fragment>
            );
          })}
        </div>
      ))}
    </div>
  );
}

function DiffBlock({ client, id, s }: { client: Client; id: PaneId; s: DiffState | null }) {
  if (!s) return <BlockLoading what="the changes" />;
  const tab = client.tabOfPane(id);
  const session = tab ? client.sessionOfTab(tab.id) : undefined;
  const can = client.role(session ?? null) !== "viewer";
  const call = (method: string, args: unknown = {}) => void client.api(`/api/blocks/${id}/call/${method}`, args);
  const machine = client.machine(id);
  const where = (p: string) => (s.repo ? `${s.repo.replace(/\/$/, "")}/${p}` : p);
  // Editors are the machine owner's, as Open in editor is.
  const owner = !client.state?.roles;
  return (
    <div class="review" data-diff={id}>
      <Bar sub class="review-bar">
        <b class="review-name">{s.name ?? "…"}</b>
        {machine && (
          <Chip kind="tag" tone="info" class="chip-gap" title={`On ${machine.name ?? machine.sprite}, a throwaway VM`}>
            VM
          </Chip>
        )}
        <span class="review-what" title={s.repo ?? ""}>
          {s.against}
        </span>
        <span class="adds">+{s.add}</span>
        <span class="dels">−{s.del}</span>
        <span class={`review-live ${s.watching ? "on" : ""}`} title={s.watching ? "Updates as files change" : "Not watching: nobody's looking"}>
          {s.watching ? "live" : "paused"}
        </span>
        {can && s.base && (
          <select
            class="diff-base"
            data-diff-base
            title="What the working tree is compared with"
            value={s.picked ?? ""}
            onChange={async (e) => {
              let rev: string | null = e.currentTarget.value;
              e.currentTarget.value = s.picked ?? "";
              // The page's own prompt, not the browser's (UI audit #178).
              if (rev === OTHER_BASE) rev = (await askText("Compare with which revision?", s.picked ?? "", "a branch, tag or commit"))?.trim() ?? null;
              if (rev !== null) void client.api(`/api/blocks/${id}/call/base`, { rev }, "couldn't compare with that");
            }}
          >
            {BASES.map(([rev, label]) => (
              <option key={rev} value={rev}>
                {label}
              </option>
            ))}
            {s.picked && !BASES.some(([rev]) => rev === s.picked) && <option value={s.picked}>{s.picked}</option>}
            <option value={OTHER_BASE}>a revision…</option>
          </select>
        )}
        {can && (
          <IconButton label="Read it again" onClick={() => call("refresh")}>
            <ReloadIcon size="sm" />
          </IconButton>
        )}
      </Bar>
      <div class="review-body">
        {s.on_default && (
          <div class="diff-note" data-on-default>
            On {s.on_default}, so committed work on this branch isn't shown. Pick a base above to see it.
          </div>
        )}
        {s.error ? (
          <BlockError title="Can't show the changes" detail={s.error} retry={can ? () => call("refresh") : undefined} />
        ) : s.loading && !s.files.length ? (
          <BlockLoading what="the changes" />
        ) : !s.files.length ? (
          <EmptyState title="Nothing changed." why={`Compared ${s.against}. Edits show here as they're made.`} />
        ) : (
          s.files.map((f) => {
            const slash = f.path.lastIndexOf("/");
            return (
              <div key={f.path} class={`diff-file${f.open ? " open" : ""}`} data-file={f.path}>
                <button class="diff-file-head" disabled={!can} aria-expanded={!!f.open} onClick={() => call("file", { path: f.path })}>
                  <span class={`diff-st st-${f.status}`} title={f.status}>
                    {LETTER[f.status]}
                  </span>
                  <span class="diff-path">
                    {/* lint-icons: text — a rename's arrow, between the old name and the new */}
                    {f.old && <span class="dim">{f.old} → </span>}
                    <span class="dim">{f.path.slice(0, slash + 1)}</span>
                    {f.path.slice(slash + 1)}
                  </span>
                  {f.binary ? (
                    <span class="dim">binary</span>
                  ) : (
                    <>
                      <span class="adds">+{f.add}</span>
                      <span class="dels">−{f.del}</span>
                    </>
                  )}
                </button>
                {f.open && owner && f.status !== "deleted" && (
                  <div class="diff-file-acts">
                    <button class="link" data-open-editor title={`Open ${f.path} in your editor (Settings › Editor)`} onClick={() => editFile(client, id, where(f.path), firstChanged(f))}>
                      Open in editor
                    </button>
                  </div>
                )}
                {f.open && (
                  <Hunks
                    f={f}
                    can={can}
                    open={(line) => void openFile(client, id, where(f.path), line)}
                    show={(pane) => (client.info(pane) ? client.setActive(pane) : client.toast("That agent's pane is closed"))}
                  />
                )}
              </div>
            );
          })
        )}
        {s.truncated && <div class="diff-note">More changed than is shown here.</div>}
      </div>
    </div>
  );
}

/** A hunk's why, in a line. */
function whyText(w: HunkWhy): string {
  const parts = w.decisions.map((d) => `${d.id} ${d.title ?? ""}`.trim());
  if (!parts.length) parts.push("no decision");
  for (const r of w.runs) parts.push(`run ${r.id}`);
  if (w.uncommitted) parts.push(`${w.uncommitted} not committed${w.holder ? `, ${w.holder.name} holds ${w.holder.item}` : ""}`);
  return `# ${parts.join("; ")}`;
}

/** The diff as text: the list, then the open files' hunks. */
function asText(s: DiffState): string {
  const out = [`${s.name ?? ""} ${s.against} +${s.add} -${s.del}`];
  for (const f of s.files) {
    out.push(`${LETTER[f.status]} ${f.path} +${f.add} -${f.del}`);
    for (const h of f.hunks ?? []) {
      out.push(h.at);
      if (h.why) out.push(whyText(h.why));
      for (const [k, , , t] of h.lines) out.push(`${k}${t}`);
    }
  }
  return out.join("\n");
}

registerBlock("diff", (client, id): BlockView => {
  const host = document.createElement("div");
  host.className = "block block-diff";
  let state: DiffState | null = null;
  const draw = () => render(<DiffBlock client={client} id={id} s={state} />, host);
  draw();
  return {
    host,
    setVisible: (v) => (host.style.display = v ? "" : "none"),
    update: (s) => {
      state = s as DiffState;
      draw();
    },
    title: () => `Changes: ${state?.name ?? "…"}`,
    text: () => (state ? asText(state) : ""),
    focus: () => host.querySelector<HTMLElement>("button")?.focus({ preventScroll: true }),
    dispose: () => {
      lastFile.delete(id);
      render(null, host);
      host.remove();
    },
  };
});
