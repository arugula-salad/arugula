// Agent blocks (M6b): an agent run as messages, thoughts and tool-call
// cards, with its commands' output as text (in a read-only terminal if it
// has colours or redraws its line), permission
// requests as approve/deny cards, questions and forms as cards (M6c), and a
// composer, which takes images and files pasted, dropped or picked (M71).
// Works the same on a phone.

import { render } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Client } from "../client";
import type { PaneId } from "../../shared/proto";
import { AdapterHelp, installAdapter, type Adapter } from "../ui/adapter";
import { askText } from "../../shared/ui/menu";
import { answeredLine, mayAnswer } from "../ui/term-ask";
import { registerBlock, type BlockView } from "./view";
import { AgentLog, strip, type Entry } from "./agent-log";
import { BlockLoading } from "./block-states";
import { openFile } from "./diff";
import { workChip } from "../../shared/boards/text";
import { platformHref } from "../platform-links";
import { ContextStrip, CostEstimate, type AgentContext, type Estimate } from "./agent-context";
import { headline, type Ask } from "../../shared/ask";
import { askNeed, NeedRow } from "../../shared/kit/need-row";
import { needAge } from "../../shared/needs-you";
import { pick, store } from "../upload";
import { Chip, ObjectChip } from "../../shared/ui/state-chip";
import { Bar } from "../../shared/ui/bar";
import { CloseIcon, IconButton } from "../../shared/ui/icons";
import { Modal } from "../../shared/ui/modal";
import { control } from "../../shared/controls";
import { hintOf, pressed } from "../../shared/keys";
import { McpAuthStrip, type McpAuth } from "./mcp-auth";
import { hiddenSignIns } from "./mcp-auth-rows";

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
  /** The same, each with its id and who sent it (Arugula #2279); a daemon
   * from before says only `queued`. */
  queue?: QueuedMessage[];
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
  /** Its MCP servers that need a sign-in (Arugula #2392): null when none. */
  mcp_auth?: McpAuth | null;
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

export const STATUS: Record<AgentState["status"], string> = {
  starting: "Starting",
  ready: "Ready",
  working: "Working",
  stopped: "Stopped",
  exited: "Stopped",
};

export function money(n: number, currency: string | null) {
  const sym = !currency || currency === "USD" ? "$" : `${currency} `;
  return `${sym}${n < 0.01 ? n.toFixed(4) : n.toFixed(2)}`;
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
          const now = newestOwn(s, client.me());
          if (now !== undefined && !e.isComposing && !text.trim() && !attached.length && pressed(control("panel-send-now").keys, e)) {
            e.preventDefault();
            void sendNow(client, id, now);
          }
          // Enter sends on a keyboard; on a phone, the Send button does.
          else if (e.key === "Enter" && !e.shiftKey && !matchMedia("(pointer: coarse)").matches) {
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

export interface QueuedMessage {
  id: number;
  text: string;
  /** Someone other than the block's owner, by name. */
  by: string | null;
  /** The principal that sent it (`owner`, `tailnet:…`); none for an agent's or a mention's. */
  who?: string | null;
  mention: boolean;
}

/** Sent by `me` (a principal, as `Client.me()`): only its sender may send it now. */
const own = (q: QueuedMessage, me: string) => !q.mention && !!q.who && q.who === me;

/** The id of `me`'s newest queued message, for ⌘↵. */
export const newestOwn = (s: AgentState, me: string): number | undefined => s.queue?.filter((q) => own(q, me)).at(-1)?.id;

/** Send now (Arugula #2279): the agent's turn stops and this queued message goes next. */
export const sendNow = (client: Client, id: PaneId, q: number) => client.api(`/api/blocks/${id}/call/interrupt`, { id: q }, "couldn't send it now");

/** What waits for the turn to end, a line each (Arugula #2279): the ones
 * `me` sent have Send now, which stops the turn for it, as Esc then the
 * message does in Claude Code. A daemon from before lists only the words. */
export function QueuedLines({ s, me, sendNow }: { s: AgentState; me: string; sendNow?: (id: number) => void }) {
  if (!s.queued.length) return null;
  if (!s.queue) return <div class="agent-note">Queued: {s.queued.join(" · ")}</div>;
  const hint = hintOf({ ...control("panel-send-now"), run: () => {} });
  const newest = newestOwn(s, me);
  return (
    <>
      {s.queue.map((q) => (
        <div key={q.id} class="agent-note agent-queued" data-queued={q.id}>
          Queued: {q.text}
          {sendNow && own(q, me) && " · "}
          {sendNow && own(q, me) && (
            <button
              type="button"
              class="link"
              data-send-now={q.id}
              title={`Stop its turn and send this now${q.id === newest && hint ? ` (${hint} in an empty box)` : ""}`}
              onClick={() => sendNow(q.id)}
            >
              Send now
            </button>
          )}
        </div>
      ))}
    </>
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
  const archived = s.agent === "managoat";
  const stopped = s.status === "stopped" || s.status === "exited";
  // M33: a conversation opened here, not continued yet.
  const opened = !archived && !!s.import && !s.import.continued;
  const open = s.asks.filter((a) => !a.accepted);
  // A server's sign-in page is the strip's (Arugula #2392), not a card here.
  const signIns = new Set(s.mcp_auth?.servers.map((m) => m.ask).filter((a) => a != null));
  const cards = s.asks.filter((a) => !signIns.has(a.id));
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
      {!archived && <McpAuthStrip client={client} id={id} auth={s.mcp_auth} owner={!client.state?.roles} />}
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
        <AgentLog
          entries={s.entries}
          from={s.entries_from}
          id={id}
          // The error the strip by the composer says; and an open question,
          // which its card says: answered, the row is the transcript's record.
          skip={(e, i) => (e.type === "note" && repeats && i === last) || (e.type === "tool" && e.name === "AskUserQuestion" && open.length > 0 && e.status !== "completed" && e.status !== "failed")}
          image={(name) => <KeptImage key={name} client={client} id={id} name={name} />}
          // An archived Managoat conversation's paths were in its sandbox, not here.
          openAt={client.state?.roles || archived ? undefined : (path) => void openFile(client, id, path, null)}
        />
        {s.status === "working" && !s.pending.length && !open.length && <div class="agent-working">Working…</div>}
        <QueuedLines s={s} me={client.me()} sendNow={(q) => void sendNow(client, id, q)} />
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
      {cards.length > 0 && can && (
        <div class="agent-asks">
          {cards.map((a) => (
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
      // Arugula #2414: for the pane menu's "Show hidden sign-ins".
      hiddenSignIns.set(id, state.mcp_auth?.servers.filter((m) => m.hidden).length ?? 0);
      draw();
    },
    title: () => state?.title ?? state?.label ?? "agent",
    text: () => (state ? plain(state) : ""),
    focus: () => host.querySelector<HTMLElement>(".agent-composer textarea")?.focus(),
    dispose: () => {
      off();
      hiddenSignIns.delete(id);
      forgetKept(client, id);
      render(null, host);
      host.remove();
    },
  };
});
