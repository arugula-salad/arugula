import { AgentMessage } from "../../shared/agent-message";
// Agent blocks (M6b): an agent run as messages, thoughts and tool-call
// cards, with its commands' output as text (in a read-only terminal if it
// has colours or redraws its line), permission
// requests as approve/deny cards, questions and forms as cards (M6c), and a
// composer, which takes images and files pasted, dropped or picked (M71).
// Works the same on a phone.

import { render, type ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import type { Client } from "../client";
import type { PaneId } from "../../shared/proto";
import { palette, TERMINAL_FONT, terminalTheme } from "../../shared/appearance";
import { AdapterHelp, installAdapter, type Adapter } from "../ui/adapter";
import { askText } from "../../shared/ui/menu";
import { answeredLine, mayAnswer } from "../ui/term-ask";
import { registerBlock, type BlockView } from "./view";
import { BlockLoading } from "./block-states";
import { openFile } from "./diff";
import { workChip } from "../../shared/boards/text";
import { platformHref } from "../platform-links";
import { ContextStrip, CostEstimate, type AgentContext, type Estimate } from "./agent-context";
import { headline, type Ask, type Question } from "../../shared/ask";
import { askNeed, NeedRow } from "../../shared/kit/need-row";
import { needAge } from "../../shared/needs-you";
import { pick, store } from "../upload";
import { Chip, ObjectChip } from "../../shared/ui/state-chip";
import { Bar } from "../../shared/ui/bar";
import { CloseIcon, IconButton } from "../../shared/ui/icons";
import { Modal } from "../../shared/ui/modal";

export interface Tool {
  type: "tool";
  id: string;
  /** The agent's name for it (AskUserQuestion), when it says. */
  name?: string;
  title: string;
  kind: string;
  status: string;
  command?: string;
  output: string;
  exit?: number;
  text: string;
  locations: string[];
  questions?: Question[];
  started_ms: number;
  ended_ms?: number;
  forgotten?: boolean;
}

/** #79: an opened conversation's entry off the branch Continue resumes. */
type Mark = { forgotten?: boolean };

export type Entry =
  | ({ type: "user"; text: string; images?: string[]; at_ms: number } & Mark)
  | ({ type: "agent"; text: string; id?: string } & Mark)
  | ({ type: "thought"; text: string; id?: string } & Mark)
  | ({ type: "note"; text: string; at_ms: number } & Mark)
  | Tool;

export interface Perm {
  id: string;
  tool_call_id: string;
  tool: string;
  title: string;
  kind: string;
  command?: string;
  options: { id: string; name: string; kind: string }[];
  at_ms: number;
}

/** `#N · board`, linking to the board's row on the platform page; `#N` alone when it is on no board, or without a platform page to open. */
function WorkChip({ work }: { work: NonNullable<AgentState["work"]> }) {
  const c = workChip(work.issue, work.boards?.[0]);
  const href = c.path ? platformHref(c.path) : undefined;
  const more = (work.boards?.length ?? 0) > 1 ? ` (and ${work.boards!.length - 1} more board${work.boards!.length > 2 ? "s" : ""})` : "";
  return href ? (
    <ObjectChip href={href} target="_blank" rel="noopener noreferrer" title={`On ${work.issue}'s row${more}`} data-work-chip>{c.label}</ObjectChip>
  ) : (
    <ObjectChip title={`Started on ${work.issue}`} data-work-chip>{c.label}</ObjectChip>
  );
}

export interface AgentState {
  agent: "claude" | "codex" | "managoat" | "acp";
  label: string;
  title: string | null;
  /** The issue it was started on, and the boards it is on (#372). */
  work?: { issue: string; boards?: { project: string; board: string; title: string; row: string }[] } | null;
  cwd: string | null;
  vm: boolean;
  session_id: string | null;
  server: { name?: string; title?: string; version?: string } | null;
  status: "starting" | "ready" | "working" | "stopped" | "exited";
  attention: string;
  error: string | null;
  /** Its adapter isn't installed here, or has no Node (#111). */
  adapter: Adapter | null;
  last_stop: string | null;
  current_tool: { id: string; title: string; kind: string } | null;
  pending: Perm[];
  /** Open questions and forms. */
  asks: Ask[];
  queued: string[];
  cost: { total: number; currency: string | null; last_turn: number | null } | null;
  tokens: { total: number; last_turn: Record<string, number> | null };
  turns: number;
  allow: { tool: string; title?: string }[];
  /** M44's Managoat agent worn here (retired): only on a block saved
   *  wearing one, which says why it won't start. */
  as_fountain?: string | null;
  /** M76: the recipe it runs as (a Claude Code subagent), by name. */
  recipe?: string | null;
  worn?: Worn | null;
  wearing?: boolean;
  /** A Claude Code conversation this block opened (M33). */
  import: {
    source: "terminal" | "desktop" | "vscode" | "other";
    path: string;
    title: string | null;
    /** Continued here: from now on it's this block's. */
    continued: boolean;
    /** Another process has it open now. */
    held: { pid: number; pane: PaneId | null; block: PaneId | null; status: string; place: string } | null;
  } | null;
  entries_from: number;
  entries: Entry[];
  /** The models the session offers, and the one it's on. */
  models?: { value: string; name: string; description: string | null }[];
  model?: string | null;
  /** From the transcript (#397): null before it has said anything. */
  context?: AgentContext | null;
  /** What it and its subagents cost at API list prices, from their
   *  transcripts (#398): null before they've used any tokens. */
  estimate?: Estimate | null;
}

interface Worn {
  agent: string;
  model: string | null;
  plugin: string;
  skills: string[];
  skills_missing: string[];
  servers: { name: string; kind: string; vars: string[] }[];
  left_out: { name: string; why: string }[];
  /** M76: worn from this subagent file. */
  recipe?: string | null;
}

/** What a worn recipe (M76) brought (its skills and MCP servers), and
 *  what didn't carry over. A block saved wearing a Managoat agent (M44,
 *  retired) shows its name, and the reason it won't start. */
function WornBar({ s }: { s: AgentState }) {
  const as = s.as_fountain || s.recipe;
  if (!as) return null;
  const w = s.worn;
  if (!w) {
    return (
      <div class="agent-worn" data-worn={as}>
        <span class="agent-worn-as">as {as}</span> <span class="dim">{s.wearing ? "putting it on…" : ""}</span>
      </div>
    );
  }
  const from = w.recipe ? `the recipe ${w.recipe}` : w.agent;
  const missing = [...w.left_out.map((l) => `${l.name}: ${l.why}`), ...w.skills_missing.map((m) => `skill ${m}`)];
  return (
    <div class="agent-worn" data-worn={w.agent}>
      <span class="agent-worn-as" title={`${from}${w.model ? ` (${w.model})` : ""}`}>as {w.agent}</span>
      <span class="ws-tags">
        {w.skills.map((k) => (
          <Chip key={`s-${k}`} kind="tag" title={`skill (${w.plugin}:${k})`} data-worn-skill={k}>
            {k}
          </Chip>
        ))}
        {w.servers.map((m) => (
          <Chip key={`m-${m.name}`} kind="tag" title={m.vars.length ? m.vars.join("\n") : "MCP server"} data-worn-server={m.name}>
            ⚙ {m.name}
          </Chip>
        ))}
      </span>
      {missing.length > 0 && (
        <span class="agent-worn-missing" data-worn-missing title={missing.join("\n")}>
          didn't carry over: {[...w.left_out.map((l) => l.name), ...w.skills_missing.map((m) => m.split(" ")[0])].join(", ")}
        </span>
      )}
    </div>
  );
}

/** What the block no longer holds, in the agent's and the chat's same
 * words (UI audit #178). */
export function EarlierNote({ n, id }: { n: number; id: PaneId }) {
  return (
    <div class="agent-note">
      {n} earlier {n === 1 ? "entry isn't" : "entries aren't"} shown here: <code>arugula capture %{id}</code> has them.
    </div>
  );
}

export const STATUS: Record<AgentState["status"], string> = {
  starting: "Starting",
  ready: "Ready",
  working: "Working",
  stopped: "Stopped",
  exited: "Stopped",
};

const strip = (s: string) => s.replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, "").replace(/\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g, "");

/** Tool cards older than this many show plain text instead of a terminal. */
const LIVE_TERMINALS = 30;

/** Output only a terminal can draw: escape codes, or a carriage return that
 * overwrites its line. Most has neither (Claude Code's never does), and a
 * `<pre>` draws that for far less: each terminal adds `<style>` tags, which
 * make the browser restyle the whole page, every other block's included. */
const NEEDS_TERMINAL = /\x1b|\r(?!\n)/;

export function money(n: number, currency: string | null) {
  const sym = !currency || currency === "USD" ? "$" : `${currency} `;
  return `${sym}${n < 0.01 ? n.toFixed(4) : n.toFixed(2)}`;
}

/** A command's output, drawn by a read-only terminal (ANSI and all). */
function Output({ data }: { data: string }) {
  const host = useRef<HTMLDivElement>(null);
  const term = useRef<{ t: Terminal; fit: FitAddon; written: string } | null>(null);
  const lines = Math.min(Math.max(data.split("\n").length, 1), 16);
  useLayoutEffect(() => {
    const t = new Terminal({
      theme: { ...terminalTheme(), background: palette().ui.letterbox },
      disableStdin: true,
      convertEol: true,
      cursorStyle: "underline",
      cursorInactiveStyle: "none",
      fontSize: 12,
      fontFamily: TERMINAL_FONT,
      rows: lines,
      cols: 80,
      scrollback: 2000,
    });
    const fit = new FitAddon();
    t.loadAddon(fit);
    t.open(host.current!);
    term.current = { t, fit, written: "" };
    const resize = () => {
      const d = fit.proposeDimensions();
      if (d && d.cols > 0) t.resize(d.cols, t.rows);
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(host.current!);
    return () => {
      ro.disconnect();
      t.dispose();
      term.current = null;
    };
  }, []);
  useEffect(() => {
    const cur = term.current;
    if (!cur) return;
    if (cur.t.rows !== lines) cur.t.resize(cur.t.cols, lines);
    if (data.startsWith(cur.written)) {
      cur.t.write(data.slice(cur.written.length));
    } else {
      cur.t.reset();
      cur.t.write(data);
    }
    cur.written = data;
  }, [data, lines]);
  return <div class="agent-output" ref={host} />;
}

/** A command's output with no terminal: scrolled to its end, as a terminal
 * is, by the box's reversed column rather than by measuring it. */
function PlainOutput({ data }: { data: string }) {
  return (
    <pre class="agent-tool-text agent-tool-tail">
      <span>{data}</span>
    </pre>
  );
}

function ToolCard({ t, live, openAt }: { t: Tool; live: boolean; openAt?: (path: string) => void }) {
  const [open, setOpen] = useState(true);
  const icon = t.name === "AskUserQuestion" ? "?" : { execute: "$", edit: "✎", read: "◱", delete: "✕", move: "→", search: "⌕", fetch: "↓", think: "…" }[t.kind] ?? "⚙";
  const body = t.output || t.text;
  // Every update draws every card: look through the output, or strip it, once.
  const terminal = useMemo(() => NEEDS_TERMINAL.test(t.output), [t.output]);
  const plain = useMemo(() => (terminal ? strip(t.output) : t.output), [terminal, t.output]);
  return (
    <div class={`agent-tool ${t.status}${live && terminal ? " agent-tool-term" : ""}`} data-tool={t.id}>
      <button class="agent-tool-head" onClick={() => setOpen(!open)} aria-expanded={open}>
        <span class="agent-tool-icon">{icon}</span>
        <span class="agent-tool-title">{t.title || t.kind || "tool"}</span>
        <span class={`agent-tool-status ${t.status}`}>
          {t.status === "in_progress" ? "running" : t.status}
          {t.exit != null && t.exit !== 0 ? ` (exit ${t.exit})` : ""}
        </span>
      </button>
      {open && (
        <>
          {t.command && t.command !== t.title && <pre class="agent-tool-cmd">$ {t.command}</pre>}
          {t.locations.length > 0 && (
            <div class="agent-tool-locs">
              {t.locations.map((l) => (
                <span key={l} class="agent-tool-loc">
                  {l}
                  {openAt && " "}
                  {openAt && (
                    <button class="link" data-open-file={l} title={`Open ${l}`} onClick={() => openAt(l)}>
                      Open file
                    </button>
                  )}{" "}
                </span>
              ))}
            </div>
          )}
          {t.output ? (
            live && terminal ? <Output data={t.output} /> : <PlainOutput data={plain} />
          ) : body ? (
            <pre class="agent-tool-text">{body}</pre>
          ) : null}
        </>
      )}
    </div>
  );
}

/** The first word of a command: what a standing rule allows by default
 * (#166). Anything else is the whole tool. */
function firstWord(p: Perm): string {
  return p.tool === "Bash" ? (p.command ?? p.title).trim().split(/\s+/)[0] ?? "" : "";
}

function PermCard({ client, id, p, cwd, owner }: { client: Client; id: PaneId; p: Perm; cwd: string | null; owner: boolean }) {
  const call = (method: string, args: unknown) => void client.api(`/api/blocks/${id}/call/${method}`, args, `couldn't ${method}`);
  const always = p.options.some((o) => o.kind === "allow_once");
  // #166: "From now on…" makes a standing rule the daemon keeps, for this
  // directory or every block (the owner's to make).
  const [standing, setStanding] = useState(false);
  const [scope, setScope] = useState<"cwd" | "everywhere">(cwd ? "cwd" : "everywhere");
  const [prefix, setPrefix] = useState(() => firstWord(p));
  return (
    <div class="agent-perm" role="alertdialog" aria-label={`Allow ${p.title}?`}>
      <div class="agent-perm-q">
        {p.tool} wants to run
      </div>
      <pre class="agent-perm-cmd">{p.command ?? p.title}</pre>
      <div class="agent-perm-buttons">
        <button class="primary" onClick={() => call("approve", { id: p.id })}>
          Approve
        </button>
        {always && (
          <button class="secondary" title={`Allow ${p.title} from now on, in this block`} onClick={() => call("approve", { id: p.id, option: "always" })}>
            Always
          </button>
        )}
        <button class="secondary danger" onClick={() => call("deny", { id: p.id })}>
          Deny
        </button>
        <button
          class="link"
          onClick={async () => {
            const reason = await askText("Deny, and say why", "", "the reason");
            if (reason !== null) call("deny", { id: p.id, reason });
          }}
        >
          Deny with reason…
        </button>
        {always && owner && !standing && (
          <button class="link" onClick={() => setStanding(true)}>
            From now on…
          </button>
        )}
      </div>
      {standing && (
        <form
          class="agent-perm-standing"
          aria-label="A standing rule"
          onSubmit={(e) => {
            e.preventDefault();
            call("approve", { id: p.id, option: "always", scope, prefix: prefix.trim() || undefined });
          }}
        >
          <label>
            Allow {p.tool}
            <input name="prefix" value={prefix} placeholder="any" onInput={(e) => setPrefix(e.currentTarget.value)} />
            <span class="dim">{prefix.trim() ? "commands starting with this" : "anything"}</span>
          </label>
          <label>
            <select name="scope" value={scope} onChange={(e) => setScope(e.currentTarget.value as "cwd" | "everywhere")}>
              {cwd && <option value="cwd">in {cwd} and below</option>}
              <option value="everywhere">in every agent block</option>
            </select>
          </label>
          <div class="agent-perm-buttons">
            <button class="primary" type="submit">
              Allow from now on
            </button>
            <button type="button" class="link" onClick={() => setStanding(false)}>
              Cancel
            </button>
          </div>
          <p class="dim">On this machine; forget it from Settings, Permission rules…</p>
        </form>
      )}
    </div>
  );
}

/** The types a kept image can be (the daemon's `images::mime`): raster
 * pictures only, never SVG or HTML. The page opens nothing else it's sent
 * as one. */
const KEPT_TYPES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp"]);

/** Images the blocks keep (M71), fetched once per host, block and name:
 * each the data: URL it is shown from. A data: URL and not a blob: URL
 * because control serves this client with `img-src 'self' data: https:`
 * (no blob:), so a blob URL shows nothing for someone who comes in through
 * control (Arugula #85); the Doc block's pictures do the same (#965). Each
 * block's own are dropped when the block is closed (`forgetKept`). */
const kept = new Map<string, Map<string, Promise<string | null>>>();

/** Whose images `kept` files them under: the host's and the block's. */
const keptKey = (client: Client, id: PaneId) => `${client.base} ${id}`;

function keptImage(client: Client, id: PaneId, name: string): Promise<string | null> {
  const key = keptKey(client, id);
  const mine = kept.get(key) ?? new Map<string, Promise<string | null>>();
  kept.set(key, mine);
  let p = mine.get(name);
  if (!p) {
    p = client
      .request("POST", `/api/blocks/${id}/call/image`, { name })
      .then(async (res) => {
        if (!res.ok) return null;
        const { mime, data } = await res.json<{ mime: string; data: string }>();
        // The bytes go into a URL: only a picture's type, and base64 alone.
        if (!KEPT_TYPES.has(mime) || !/^[A-Za-z0-9+/]*={0,2}$/.test(data)) return null;
        return `data:${mime};base64,${data}`;
      })
      .catch(() => null);
    const asked = p;
    // A failed fetch is asked again the next time the image is drawn.
    void asked.then((u) => u === null && mine.get(name) === asked && mine.delete(name));
    mine.set(name, p);
  }
  return p;
}

/** The block `id` on `client`'s host is closed: its images' URLs go. */
export function forgetKept(client: Client, id: PaneId) {
  kept.delete(keptKey(client, id));
}

export function KeptImage({ client, id, name }: { client: Client; id: PaneId; name: string }) {
  const [url, setUrl] = useState<string | null>(null);
  const [full, setFull] = useState(false);
  useEffect(() => {
    let live = true;
    void keptImage(client, id, name).then((u) => live && setUrl(u));
    return () => {
      live = false;
    };
  }, [id, name]);
  if (!url) return <span class="agent-image missing">image</span>;
  // A click shows it full size over the page: a new tab can't open a data:
  // URL (browsers refuse to navigate to one).
  return (
    <>
      <button type="button" class="agent-image" aria-label="Show the image full size" data-kept-image={name} onClick={() => setFull(true)}>
        <img src={url} alt="image" />
      </button>
      {full && (
        <Modal class="image-viewer" backdropClass="image-viewer-backdrop" backdropProps={{ "data-image-viewer": "" }} label="Image" close={() => setFull(false)} x={false}>
          <img src={url} alt="image" />
          <div class="image-viewer-bar">
            <a href={url} download={name}>
              Download
            </a>
            <IconButton label="Close" data-viewer-close onClick={() => setFull(false)}>
              <CloseIcon size="sm" />
            </IconButton>
          </div>
        </Modal>
      )}
    </>
  );
}

/** A file waiting in the composer, with a preview if it's an image. */
function Attached({ file, remove }: { file: File; remove: () => void }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!file.type.startsWith("image/")) return;
    // A data: URL, as the kept ones are (control's CSP has no blob:).
    let live = true;
    const r = new FileReader();
    r.onload = () => live && typeof r.result === "string" && setUrl(r.result);
    r.readAsDataURL(file);
    return () => {
      live = false;
      r.abort();
    };
  }, [file]);
  return (
    <span class="agent-attached-file" title={file.name}>
      {url ? <img src={url} alt={file.name} /> : <span class="agent-attached-name">{file.name || "file"}</span>}
      <IconButton label={`Remove ${file.name || "file"}`} onClick={remove}>
        <CloseIcon size="sm" />
      </IconButton>
    </span>
  );
}

/** Files in a paste or a drop. */
export function filesOf(data: DataTransfer | null): File[] {
  return data ? [...data.files] : [];
}

export function AgentComposer({
  client,
  id,
  s,
  attached,
  setAttached,
  placeholder = "Message the agent…",
}: {
  client: Client;
  id: PaneId;
  s: AgentState;
  attached: File[];
  setAttached: (f: File[]) => void;
  /** What the empty box says when nothing's running. */
  placeholder?: string;
}) {
  const [text, setText] = useState("");
  const [sending, setSending] = useState<string | null>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const send = async () => {
    const t = text.trim();
    if ((!t && !attached.length) || sending) return;
    let files: string[] = [];
    if (attached.length) {
      try {
        files = await store((m, p, b) => client.request(m, p, b), id, attached, setSending);
      } catch (e) {
        setSending(null);
        client.toast((e as Error).message);
        return;
      }
    }
    setSending(null);
    if (await client.api(`/api/blocks/${id}/call/send`, { text: t, files }, "couldn't send")) {
      setText("");
      setAttached([]);
    }
  };
  const busy = s.status === "working" || (s.status === "starting" && s.queued.length > 0);
  const opened = s.import && !s.import.continued;
  return (
    <form
      class="agent-composer"
      onSubmit={(e) => {
        e.preventDefault();
        void send();
      }}
    >
      {(attached.length > 0 || sending) && (
        <div class="agent-attached">
          {attached.map((f, i) => (
            <Attached key={i} file={f} remove={() => setAttached(attached.filter((_, j) => j !== i))} />
          ))}
          {sending && <span class="agent-attached-note">{sending}</span>}
        </div>
      )}
      <button
        type="button"
        class="attach"
        aria-label="Attach files"
        title="Attach images or files"
        onClick={() => void pick().then((f) => f.length && setAttached([...attached, ...f]))}
      >
        📎
      </button>
      <textarea
        ref={area}
        rows={1}
        value={text}
        onPaste={(e) => {
          // A screenshot or a copied file: attached, not pasted as text.
          const files = filesOf(e.clipboardData);
          if (!files.length) return;
          e.preventDefault();
          setAttached([...attached, ...files]);
        }}
        placeholder={busy ? "Queue a message…" : opened ? (s.import?.held ? "Fork it to go on here" : "Continue the conversation…") : placeholder}
        onInput={(e) => setText((e.currentTarget as HTMLTextAreaElement).value)}
        onKeyDown={(e) => {
          // Enter sends on a keyboard; on a phone, the Send button does.
          if (e.key === "Enter" && !e.shiftKey && !matchMedia("(pointer: coarse)").matches) {
            e.preventDefault();
            void send();
          }
        }}
      />
      {/* The agent's one Stop (Lift 6a): a question it asks has none of its own. */}
      {busy || s.asks.some((a) => !a.accepted) ? (
        <button type="button" class="secondary danger" onClick={() => void client.api(`/api/blocks/${id}/call/cancel`, {}, "couldn't stop it")}>
          Stop
        </button>
      ) : null}
      <button type="submit" class="primary" disabled={(!text.trim() && !attached.length) || !!sending}>
        Send
      </button>
    </form>
  );
}

function AgentBlock({ client, id, s }: { client: Client; id: PaneId; s: AgentState | null }) {
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  // Files for the next prompt (M71), dropped anywhere on the block.
  const [attached, setAttached] = useState<File[]>([]);
  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  });
  // The log shrinks when an ask's card opens (or grows) under it: it keeps
  // its end in view, so the last message ends above the card (Arugula #1752).
  const log = !!s;
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      if (stick.current) el.scrollTop = el.scrollHeight;
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [log]);
  if (!s) return <BlockLoading what="the agent" />;
  const tools = s.entries.filter((e) => e.type === "tool");
  const liveFrom = tools.length > LIVE_TERMINALS ? (tools[tools.length - LIVE_TERMINALS] as Tool).id : null;
  let live = liveFrom === null;
  const archived = s.agent === "managoat";
  const stopped = s.status === "stopped" || s.status === "exited";
  // M33: a conversation opened here, not continued yet.
  const opened = !archived && !!s.import && !s.import.continued;
  const open = s.asks.filter((a) => !a.accepted);
  const call = (method: string, args: unknown) => void client.api(`/api/blocks/${id}/call/${method}`, args, `couldn't ${method}`);
  // M29: who answered last, and whether this person may answer at all.
  const answered = client.info(id)?.answered ?? null;
  // #450: what Claude Code says from inside (its arugula-live mod) wins over
  // what its transcript says. Its own cost wins over the estimate whenever
  // it reports one: the mod's, else claude-agent-acp's (the SDK's figure).
  const ctx = client.info(id)?.live ?? s.context ?? null;
  const adapter = !!s.server?.name?.includes("claude-agent-acp") && !!s.cost && (s.cost.currency ?? "USD") === "USD" ? s.cost.total : null;
  const own = (ctx?.source === "live" ? ctx.cost_usd : null) ?? adapter;
  const can = !archived && mayAnswer(client, id);
  // The daemon says an error twice, as a note and as the error: the strip
  // by the composer says it, so the note it repeats doesn't (UI audit #178).
  const last = s.entries.length - 1;
  const repeats = !!s.error && s.entries[last]?.type === "note" && s.entries[last].text.toLowerCase().includes(s.error.toLowerCase());
  const chip = archived ? "Archived" : s.pending.length || open.length ? null : s.import && !s.import.continued ? (s.import.held ? "Open elsewhere" : "Conversation") : STATUS[s.status];
  return (
    <div
      class="agent"
      onDragOver={(e) => {
        if (e.dataTransfer?.types.includes("Files")) e.preventDefault();
      }}
      onDrop={(e) => {
        const files = filesOf(e.dataTransfer);
        if (!files.length) return;
        e.preventDefault();
        setAttached([...attached, ...files]);
      }}
    >
      <Bar sub class="agent-bar">
        {chip && <span class={`agent-status ${s.status}`}>{chip}</span>}
        <span class="agent-name" aria-description={chip ? undefined : "Needs you"} title={s.server?.name ? `${s.server.name} ${s.server.version ?? ""}` : undefined}>
          {s.title ?? s.label}
        </span>
        {s.work && <WorkChip work={s.work} />}
        {s.vm && (
          <Chip kind="tag" tone="info" class="chip-gap" title="Runs on this tab's throwaway VM">
            VM
          </Chip>
        )}
        <span class="agent-spacer" />
        {ctx && <ContextStrip c={ctx} />}
        {(s.estimate || own != null) && <CostEstimate e={s.estimate} claude={own} />}
        {/* What an agent with no transcript we read says it cost: its own estimate. */}
        {s.cost && !s.estimate && own == null && (
          <span class="agent-cost" title={`What the agent reports this session cost: its own estimate, not a bill. ${s.turns} turns, ${s.tokens.total} tokens.`}>
            ≈ {money(s.cost.total, s.cost.currency)}
            {s.cost.last_turn != null && s.turns > 1 ? ` (last ${money(s.cost.last_turn, s.cost.currency)})` : ""}
          </span>
        )}
        {stopped && !opened && !archived && (
          <button onClick={() => void client.api(`/api/blocks/${id}/call/start`, {}, "couldn't start it")}>Resume</button>
        )}
        {opened && s.import?.held?.pane != null && client.info(s.import.held.pane) && (
          <button onClick={() => client.focusPane(s.import!.held!.pane!)}>Go to pane %{s.import.held.pane}</button>
        )}
        {opened && (
          <button
            data-continue
            disabled={!!s.import?.held}
            title={s.import?.held ? `It's ${s.import.held.place}: fork it, or continue once that's closed` : "Go on with it here"}
            onClick={() => void client.api(`/api/blocks/${id}/call/continue`, {}, "couldn't continue it")}
          >
            Continue
          </button>
        )}
        {!archived && (opened || (s.import && stopped)) && (
          <button data-fork title="A new session with its history; the original is left alone" onClick={() => void client.api(`/api/blocks/${id}/call/fork`, {}, "couldn't fork it")}>
            Fork
          </button>
        )}
      </Bar>
      <WornBar s={s} />
      {opened && (
        <div class="agent-import">
          A Claude Code conversation from {s.import!.source === "desktop" ? "the desktop app" : s.import!.source === "terminal" ? "a terminal" : s.import!.source === "vscode" ? "VS Code" : "elsewhere"}
          {s.import!.held ? `, ${s.import!.held.place}: this follows it as it goes. Fork it to go on here.` : ". Continue it to go on here."}
        </div>
      )}
      <div
        class="agent-log"
        ref={scroller}
        onScroll={(e) => {
          const el = e.currentTarget as HTMLDivElement;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
      >
        {s.entries_from > 0 && <EarlierNote n={s.entries_from} id={id} />}
        {rows(s.entries, (e, i) => {
          switch (e.type) {
            case "user":
              return (
                <div key={i} class="agent-user">
                  {e.text}
                  {e.images?.length ? (
                    <div class="agent-images">
                      {e.images.map((name) => (
                        <KeptImage key={name} client={client} id={id} name={name} />
                      ))}
                    </div>
                  ) : null}
                </div>
              );
            case "agent":
              return <AgentMessage key={i} text={e.text} />;
            case "thought":
              return <AgentMessage key={i} text={e.text} thought />;
            case "note":
              if (repeats && i === last) return null;
              return (
                <div key={i} class="agent-note">
                  {e.text}
                </div>
              );
            case "tool": {
              if (e.id === liveFrom) live = true;
              // While its card shows, the card says it; this row would say
              // it again. Answered, the row is the transcript's record.
              if (e.name === "AskUserQuestion" && open.length > 0 && e.status !== "completed" && e.status !== "failed") return null;
              // An archived Managoat conversation's paths were in its
              // sandbox, not here.
              const openAt = client.state?.roles || archived ? undefined : (path: string) => void openFile(client, id, path, null);
              return <ToolCard key={e.id} t={e} live={live} openAt={openAt} />;
            }
          }
        })}
        {s.status === "working" && !s.pending.length && !open.length && <div class="agent-working">Working…</div>}
        {s.queued.length > 0 && <div class="agent-note">Queued: {s.queued.join(" · ")}</div>}
      </div>
      {s.error && <div class="agent-error">{s.error}</div>}
      {s.adapter && stopped && (
        <AdapterHelp client={client} a={s.adapter} said then="Resume once it's done." install={() => void installAdapter(client, s.adapter!.kind, { split: id })} />
      )}
      {answered && !s.pending.length && !open.length && <div class="agent-answered">{answeredLine(answered)}</div>}
      {!archived && s.pending.map((p) =>
        can ? (
          <PermCard key={p.id} client={client} id={id} p={p} cwd={s.cwd} owner={!client.state?.roles} />
        ) : (
          <div key={p.id} class="agent-perm" role="alertdialog" aria-label={`Allow ${p.title}?`}>
            <div class="agent-perm-q">{p.tool} wants to run</div>
            <pre class="agent-perm-cmd">{p.command ?? p.title}</pre>
            <p class="ask-viewer">You're watching this session: an editor answers it.</p>
          </div>
        ),
      )}
      {s.asks.length > 0 && can && (
        <div class="agent-asks">
          {s.asks.map((a) => (
            <NeedRow
              key={a.id}
              need={askNeed(a, needAge(a.at_ms))}
              open
              ask={a}
              actions={{
                answer: (content) => call("answer", { id: a.id, content }),
                decline: () => call("decline", { id: a.id }),
              }}
            />
          ))}
        </div>
      )}
      {archived ? <p class="agent-note">Archived cloud transcript. Agents in the cloud run on cloud workspaces in your Arugula projects now.</p> : <AgentComposer client={client} id={id} s={s} attached={attached} setAttached={setAttached} />}
    </div>
  );
}

/**
 * The entries, with each run the agent won't remember after Continue (#79)
 * folded under the note the daemon puts before it.
 */
function rows(entries: Entry[], show: (e: Entry, i: number) => ComponentChildren): ComponentChildren[] {
  const out: ComponentChildren[] = [];
  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    const next = entries[i + 1];
    if (!e.forgotten && !(e.type === "note" && next?.forgotten)) {
      out.push(show(e, i));
      continue;
    }
    const label = e.forgotten ? "Not in what it remembers" : e.text;
    const run: ComponentChildren[] = [];
    let j = e.forgotten ? i : i + 1;
    for (; j < entries.length && entries[j].forgotten; j++) run.push(show(entries[j], j));
    out.push(
      <details key={`forgotten-${i}`} class="agent-forgotten">
        <summary>
          {label} <span class="agent-forgotten-n">({run.length === 1 ? "1 entry" : `${run.length} entries`})</span>
        </summary>
        {run}
      </details>,
    );
    i = j - 1;
  }
  return out;
}

/** Plain text of the transcript, roughly as `capture --text` gives it. */
function plain(s: AgentState): string {
  const out: string[] = [];
  for (const e of s.entries) {
    if (e.type === "tool") out.push(`[${e.status}] ${e.title}${e.output ? `\n${strip(e.output)}` : e.text ? `\n${e.text}` : ""}`);
    else if (e.type === "user") out.push(`> ${e.text}${(e.images ?? []).map((n) => ` [image ${n}]`).join("")}`);
    else out.push(e.text);
  }
  for (const p of s.pending) out.push(`(waiting for approval: ${p.title})`);
  for (const a of s.asks) if (!a.accepted) out.push(`(waiting for your answer: ${headline(a)})`);
  return out.join("\n");
}

registerBlock("agent", (client, id): BlockView => {
  const host = document.createElement("div");
  host.className = "block block-agent";
  let state: AgentState | null = null;
  const draw = () => render(<AgentBlock client={client} id={id} s={state} />, host);
  draw();
  // #450: what Claude Code says from inside comes on the pane, not the
  // block's state: draw again when it changes.
  const said = () => JSON.stringify(client.info(id)?.live ?? null);
  let live = said();
  const off = client.subscribe(() => {
    const now = said();
    if (now !== live) {
      live = now;
      draw();
    }
  });
  return {
    host,
    setVisible: (v) => (host.style.display = v ? "" : "none"),
    update: (s) => {
      state = s as AgentState;
      draw();
    },
    title: () => state?.title ?? state?.label ?? "agent",
    text: () => (state ? plain(state) : ""),
    focus: () => host.querySelector<HTMLElement>(".agent-composer textarea")?.focus(),
    dispose: () => {
      off();
      forgetKept(client, id);
      render(null, host);
      host.remove();
    },
  };
});
