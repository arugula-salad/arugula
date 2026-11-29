// Add Pane: a drawer that says what kind
// of pane (Open anything's box, #1602: each kind a "new …" line, a typed
// address a web page or a port, a chat room a pinned room), on which machine, in which directory and on which side of the
// active pane, shows where that is before it makes it, and then gives the
// new pane the keys. Each kind is made the way its menu item makes it (a
// split, the agent dialog, an editor, changes, a port or web page block,
// or the pull request, issue and conversation openers of *Open beside*);
// a block opens beside the active pane and, placed below, is moved there.
// An editor is VS Code or nvim (#1734), the Editor preference's picked
// first: nvim is a terminal typed as an editor (`nvim_block.open`).

import { useEffect, useRef, useState } from "preact/hooks";
import { paneIds, type Client } from "../../client";
import { openIssue, openPr } from "../../blocks";
import { directory } from "../../hosts";
import type { Node, NvimBlockOpened, NvimBlockRequest, OpenRequest, PaneId, TabView } from "../../../shared/proto";
import { editorPref } from "../../open-in-editor";
import { OPS, opPath } from "../../ops";
import { startAgent } from "../agent-dialog";
import { EditInNvim } from "../edit-in-nvim";
import { pickConversation } from "../conversations";
import { SideSheet } from "../../../shared/ui/side-sheet";
import { openPicker } from "../picker";
import { ordinal } from "../panes/layout";
import { OpenAnything, type Found, type Source } from "../../../shared/open-anything/picker";
import type { OpenKind } from "../../../shared/open-anything/match";
import { chat } from "../../../shared/chat-store";
import { dmLabel } from "../../../shared/chat/members";
import { openTeamChat } from "../../blocks/team-chat";
import { useSubscribe } from "../../../shared/ui/hooks";

// ---- whether it's open (the toolbar's button and Ctrl+Shift+E)

let open = false;
let back: HTMLElement | null = null;
/** Toolbars on the page: Ctrl+Shift+E only takes the key while one is. */
let toolbars = 0;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

export const addPane = {
  toggle() {
    if (open) return addPane.close();
    back = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    open = true;
    changed();
  },
  close(restore = true) {
    if (!open) return;
    open = false;
    changed();
    if (restore && back?.isConnected) back.focus();
    back = null;
  },
  /** Whether there's a toolbar for it to open under. */
  get available() {
    return toolbars > 0;
  },
};

export function useAddPane(): boolean {
  const [, tick] = useState(0);
  useEffect(() => {
    toolbars++;
    const fn = () => tick((t) => t + 1);
    listeners.add(fn);
    return () => {
      toolbars--;
      listeners.delete(fn);
      if (toolbars === 0) {
        open = false;
        back = null;
      }
    };
  }, []);
  return open;
}

// ---- the drawer

type Kind = "shell" | "agent" | "chat" | "editor" | "changes" | "port" | "pr" | "issue" | "web" | "conversation";
type Place = "right" | "down";
/** Which editor an Editor pane is (#1734). */
type EditorApp = "vscode" | "nvim";
/** Where it runs: this host, the tab's machine (a VM tab), or another host
 * in the home daemon's list (a shell only). */
type Where = { kind: "here" } | { kind: "machine"; id: number; name: string };

const KINDS: { kind: Kind; label: string; description: string }[] = [
  { kind: "shell", label: "Shell", description: "Run commands on a machine" },
  { kind: "agent", label: "Agent", description: "Start an AI agent in its own pane" },
  { kind: "chat", label: "Chat", description: "Talk with Claude: no tools or files" },
  { kind: "editor", label: "Editor", description: "Edit files in a code workspace" },
  { kind: "changes", label: "Changes", description: "Review code changes and diffs" },
  { kind: "port", label: "Port", description: "Preview an app running on a port" },
  { kind: "pr", label: "Pull request", description: "Its checks, reviews and timeline" },
  { kind: "issue", label: "Issue", description: "Read it, or put an agent on it" },
  { kind: "web", label: "Web page", description: "Any address, in a pane" },
  { kind: "conversation", label: "Claude Code conversation", description: "Pick one up from a terminal or the app" },
];

/** Kinds whose opener asks the rest (which agent, which PR): the drawer
 * hands over to it. */
const NEXT: Kind[] = ["agent", "pr", "issue", "conversation"];
/** Kinds that run on this machine only, as their menu items open them. */
const HERE: Kind[] = ["chat", "pr", "issue", "web", "conversation"];
/** Kinds with no working directory. */
const NO_DIR: Kind[] = ["port", "chat", "web"];

const whereKey = (w: Where) => (w.kind === "here" ? "here" : `m${w.id}`);

/** Each kind's place in Open anything's order: a "new …" line of it. */
const PICKED_AS: Record<Kind, OpenKind> = { shell: "terminal", editor: "terminal", changes: "terminal", agent: "agent", chat: "agent", conversation: "agent", pr: "pr", issue: "issue", web: "web", port: "web" };
const TITLES: Partial<Record<OpenKind, string>> = { terminal: "Terminal", agent: "Agent", chat: "Chat rooms", pr: "Pull requests", issue: "Issues", web: "Web page" };

/** What a row of the box picks: a kind (the drawer's form then says the rest), an address to open now, or a room to pin. */
type Pick = { kind: Kind } | { address: string } | { room: string };

export function AddPaneDrawer({ client, tab }: { client: Client; tab: TabView }) {
  const anchor = client.active(tab.id) ?? paneIds(tab)[0];
  const anchorMachine = anchor === undefined ? undefined : client.machine(anchor);
  const tabMachine = client.tabMachine(tab.id);
  const owner = !client.state?.roles;
  const here = directory.current || "this machine";

  const [kind, setKind] = useState<Kind>("shell");
  const [place, setPlace] = useState<Place>("right");
  // The Editor preference's, for everyone (#1734): VS Code unless it's
  // nvim, or this page can't show VS Code's site.
  const [editorApp, setEditorApp] = useState<EditorApp>(() => (editorPref() === "nvim" || !client.showsBlocks() ? "nvim" : "vscode"));
  const [where, setWhere] = useState<Where>(() => (tabMachine ? { kind: "machine", id: tabMachine.id, name: tabMachine.name ?? tabMachine.sprite } : { kind: "here" }));
  // The directory the person chose; until they do, the active pane's as it
  // is now, not as it was when the drawer opened: a `cd` that hasn't reached
  // the page yet, or one made since, would otherwise never show.
  const [chosenDir, setChosenDir] = useState<string | null>(null);
  const dir = chosenDir ?? (anchor === undefined ? "" : (client.cwd(anchor) ?? ""));
  const [port, setPort] = useState("");
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Stops waiting for the pane being made (it failed). */
  const waiting = useRef<(() => void) | null>(null);
  useSubscribe((fn) => chat.subscribe(fn));

  // What each kind may be, here and for this person (as the pane menu
  // offers them).
  const kindRefusal = (k: Kind): string | null => {
    if (k === "editor" && !owner) return "Editors are the machine owner's";
    if (k === "changes" && !owner) return "Changes are the machine owner's";
    if ((k === "pr" || k === "issue") && !owner) return "Pull requests and issues open with the machine owner's login";
    if (k === "conversation" && !owner) return "Conversations are the machine owner's";
    // nvim needs no site of its own, so an editor still opens.
    if (k === "port" && !client.showsBlocks()) return "This page can't show block sites";
    return null;
  };
  const wheres: Where[] = [
    { kind: "here" },
    ...(tabMachine ? [{ kind: "machine", id: tabMachine.id, name: tabMachine.name ?? tabMachine.sprite } as Where] : []),
  ];
  const whereRefusal = (w: Where): string | null => {
    if (w.kind !== "here" && kind === "agent") return "The agent dialog says where an agent runs";
    if (w.kind !== "here" && HERE.includes(kind)) return `${KINDS.find((k) => k.kind === kind)!.label} opens on this machine`;
    return null;
  };
  const chosenWhere = whereRefusal(where) ? { kind: "here" as const } : where;
  // The picker browses the active pane's machine: a directory means
  // something only where that pane runs.
  const dirApplies =
    anchor !== undefined &&
    ((chosenWhere.kind === "here" && !anchorMachine) || (chosenWhere.kind === "machine" && anchorMachine?.id === chosenWhere.id));
  const theDir = dirApplies ? dir.trim() : "";
  const portMatch = port.trim().match(/^:?(\d{1,5})(\/.*)?$/);

  const whereName = (w: Where) => (w.kind === "here" ? here : `VM ${w.name}`);
  const anchorName = anchor === undefined ? "" : `pane ${ordinal(tab, anchor)} (${client.title(anchor) || client.info(anchor)?.command || `%${anchor}`})`;
  const label = KINDS.find((k) => k.kind === kind)!.label;
  const what = kind === "port" ? `Port ${portMatch ? portMatch[1] : "…"}` : kind === "editor" ? (editorApp === "nvim" ? "nvim" : "VS Code") : label;
  const destination = `${what} on ${whereName(chosenWhere)}${NO_DIR.includes(kind) ? "" : ` in ${theDir || "its home directory"}`}, ${place === "right" ? "right of" : "below"} ${anchorName}`;
  const refusal =
    anchor === undefined
      ? "No pane to put it beside"
      : (kindRefusal(kind) ??
        (kind === "port" && !portMatch
          ? "Type a port number"
          : kind === "web" && !url.trim()
            ? "Type an address"
            : kind === "editor" && editorApp === "vscode" && !client.showsBlocks()
              ? "This page can't show block sites: pick nvim"
              : null));

  /** Once the new pane shows in this tab: move it below if it was opened
   * beside, give it the keys, and close. */
  const settle = (before: Set<PaneId>, moveDown: boolean, quiet = false) => {
    const started = Date.now();
    const look = () => {
      const t = client.tabView(tab.id);
      const made = t && paneIds(t).find((id) => !before.has(id));
      if (made !== undefined) {
        stop();
        if (moveDown && anchor !== undefined) client.intent({ op: "move_pane", pane: made, target: anchor, edge: "bottom" });
        client.setActive(made);
        requestAnimationFrame(() => client.viewOf(made)?.focus());
        if (!quiet) {
          setBusy(false);
          addPane.close(false);
        }
      } else if (Date.now() - started > 20_000) {
        stop();
        if (!quiet) {
          setBusy(false);
          setError("The new pane didn't show up");
        }
      }
    };
    const unsub = client.subscribe(look);
    const timer = window.setInterval(look, 1000);
    const stop = () => {
      unsub();
      clearInterval(timer);
    };
    if (!quiet) waiting.current = stop;
    look();
  };

  /** Make it: what the form says, or (`o`) an address typed in the box. */
  const create = async (o: { kind: "web" | "port"; url?: string; port?: RegExpMatchArray } | null = null) => {
    const k = o?.kind ?? kind;
    const pm = o ? (o.port ?? null) : portMatch;
    const u = o?.url ?? url;
    const no = o ? (anchor === undefined ? "No pane to put it beside" : kindRefusal(k)) : refusal;
    if (no) {
      if (o) setError(no);
      return;
    }
    if (anchor === undefined || busy) return;
    setError(null);
    const before = new Set(paneIds(tab));
    const failed = (m: string) => {
      waiting.current?.();
      setBusy(false);
      setError(m.charAt(0).toUpperCase() + m.slice(1));
    };
    const on = chosenWhere.kind === "machine" ? { host: chosenWhere.id } : tabMachine ? { local: true } : {};
    if (k === "agent") {
      // The agent dialog is how an agent starts (which one, its prompt):
      // it takes over from here.
      addPane.close();
      settle(before, place === "down", true);
      startAgent(client, { split: anchor, from: anchor, cwd: theDir || undefined });
      return;
    }
    if (k === "pr" || k === "issue" || k === "conversation") {
      // As *Open beside* opens them: their own question says which.
      addPane.close();
      settle(before, place === "down", true);
      if (k === "conversation") pickConversation(client, { split: anchor, cwd: theDir || undefined });
      else void (k === "pr" ? openPr : openIssue)(client, { split: anchor, dir: theDir || null });
      return;
    }
    setBusy(true);
    if (k === "editor" && editorApp === "nvim") {
      // A terminal running nvim, typed as an editor, where the drawer says.
      const body: NvimBlockRequest = { dir: theDir || null, file: null, line: null, local: tabMachine ? chosenWhere.kind === "here" : null };
      try {
        const res = await client.request(OPS["nvim_block.open"].method, opPath("nvim_block.open", { id: anchor }), body);
        const v = await res.json<Partial<NvimBlockOpened> & { error?: string }>().catch(() => null);
        if (!res.ok || v?.pane === undefined) return failed(v?.error ?? `couldn't open nvim (${res.status})`);
      } catch {
        return failed("couldn't open nvim");
      }
      settle(before, place === "down");
      return;
    }
    if (k === "shell") {
      settle(before, false);
      client.intent(
        {
          op: "split",
          pane: anchor,
          edge: place === "right" ? "right" : "bottom",
          ...(tabMachine ? { local: chosenWhere.kind === "here" } : {}),
          ...(theDir ? { cwd: theDir } : {}),
        },
        failed,
      );
      return;
    }
    const body: OpenRequest =
      k === "chat"
        ? { type: "chat", config: { agent: "claude" }, split: anchor, from_pane: anchor, local: true }
        : k === "editor"
        ? { type: "editor", config: theDir ? { path: theDir } : {}, split: anchor, from_pane: anchor, ...on }
        : k === "changes"
          ? { type: "diff", config: theDir ? { repo: theDir } : {}, split: anchor, from_pane: anchor, ...on }
          : k === "web"
            ? { type: "browser", config: { url: u.trim() }, split: anchor }
            : { type: "browser", config: { port: Number(pm![1]), path: pm![2] ?? "/" }, split: anchor, ...on };
    const err = await client.make("/api/blocks", body);
    if (err) return failed(err);
    settle(before, place === "down");
  };

  // Open anything (#1602): each kind a "new …" line in its group; a typed
  // address opens now, as a web page or a port; a chat room opens pinned.
  const kindRow = ({ kind: k, label }: (typeof KINDS)[number]): Found<Pick> => ({
    key: `kind:${k}`,
    kind: PICKED_AS[k],
    // Beside the team's chat rooms, Claude's chat says whose it is.
    label: k === "chat" ? "Chat with Claude" : label,
    // Its description finds it (fresh's filter); a row says only why it can't.
    refused: kindRefusal(k) ?? undefined,
    data: { "data-kind": k },
    take: { kind: k },
  });
  const groupOf = (g: OpenKind): Source<Pick> => ({
    kind: g,
    title: TITLES[g]!,
    known: [],
    fresh: (q) => {
      const rows = KINDS.filter((x) => PICKED_AS[x.kind] === g).map(kindRow);
      if (g === "web" && q.only === "web") {
        const pm = q.words.replace(/^localhost/i, "").match(/^:(\d{1,5})(\/.*)?$/);
        return [{ key: `open:${q.words}`, kind: "web", label: pm ? `Open port ${pm[1]}` : `Open ${q.words}`, take: { address: q.words } }, ...rows];
      }
      return q.only || !q.words ? (q.only ? [] : rows) : rows.filter((f) => `${f.label} ${KINDS.find((x) => `kind:${x.kind}` === f.key)?.description ?? ""}`.toLowerCase().includes(q.words.toLowerCase()));
    },
  });
  const rooms: Found<Pick>[] = chat.on === true
    ? chat.rooms
        .filter((r) => (r.kind === "channel" || r.kind === "dm") && !r.archived)
        .sort((a, b) => b.last - a.last)
        .map((r) => ({ key: r.id, kind: "chat", label: r.kind === "dm" ? `@${dmLabel(r)}` : `#${r.name}`, person: r.kind === "dm", word: r.kind === "dm" ? "DM" : "room", take: { room: r.id } }))
    : [];
  const sources: Source<Pick>[] = [groupOf("terminal"), groupOf("agent"), ...(rooms.length ? [{ kind: "chat" as const, title: TITLES.chat!, known: rooms }] : []), groupOf("pr"), groupOf("issue"), groupOf("web")];
  const pick = async (p: Pick) => {
    setError(null);
    if ("kind" in p) return void setKind(p.kind);
    if ("address" in p) {
      const pm = p.address.replace(/^localhost/i, "").match(/^:(\d{1,5})(\/.*)?$/);
      return void (await create(pm ? { kind: "port", port: pm } : { kind: "web", url: p.address }));
    }
    if (anchor === undefined) return;
    // A room of yours, pinned beside the active pane (Pin a chat room…), moved below if that's where.
    const before = new Set(paneIds(tab));
    addPane.close();
    settle(before, place === "down", true);
    await openTeamChat(client, { from: anchor, room: p.room, pinned: true });
  };

  // The sheet's Escape and backdrop close it; not while a pane is being made.
  const close = () => !busy && addPane.close();
  return (
    <SideSheet
      class="add-pane"
      title="Add a pane"
      subtitle={`${tab.name || "Current tab"} · ${anchorName}`}
      close={close}
      root={{ "data-add-pane-drawer": true }}
      closeAttrs={{ "aria-label": "Close Add Pane", disabled: busy }}
      foot={
        <>
          <button class="secondary" onClick={() => addPane.close()} disabled={busy}>
            Cancel
          </button>
          <button class="primary" data-add-pane-create disabled={!!refusal || busy} title={refusal ?? "Ctrl+Enter"} onClick={() => void create()}>
            {busy ? "Opening…" : NEXT.includes(kind) ? "Next…" : `Open ${label.toLowerCase()}`}
          </button>
        </>
      }
    >
      <div
        class="add-pane-body"
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            void create();
          }
        }}
      >
      <OpenAnything sources={sources} pick={pick} chosen={`kind:${kind}`} label="Pane type, a room or an address" />
      {kind === "editor" && (
        <div class="add-pane-row">
          <span class="add-pane-label" id="add-pane-editor">
            Editor
          </span>
          <EditInNvim
            disabled={!client.showsBlocks()}
            title={!client.showsBlocks() ? "This page can't show VS Code, so it's nvim" : undefined}
            onChange={(on) => setEditorApp(on ? "nvim" : "vscode")}
          />
        </div>
      )}
      {kind === "port" && (
        <label class="add-pane-row">
          <span class="add-pane-label">Port</span>
          <input
            class="add-pane-input"
            data-add-pane-port
            value={port}
            placeholder="port number, optionally /path"
            autocomplete="off"
            onInput={(e) => setPort(e.currentTarget.value)}
          />
        </label>
      )}
      <label class="add-pane-row">
        <span class="add-pane-label">Machine</span>
        <select
          class="add-pane-input"
          data-add-pane-machine
          value={whereKey(chosenWhere)}
          onChange={(e) => {
            const w = wheres.find((x) => whereKey(x) === e.currentTarget.value);
            if (w) setWhere(w);
          }}
        >
          {wheres.map((w) => (
            <option key={whereKey(w)} value={whereKey(w)} disabled={!!whereRefusal(w)}>
              {whereName(w)}
              {w.kind === "here" ? " (this machine)" : w.kind === "machine" ? " (the tab's)" : ""}
            </option>
          ))}
        </select>
      </label>
      {kind === "web" && (
        <label class="add-pane-row">
          <span class="add-pane-label">Address</span>
          <input
            class="add-pane-input"
            data-add-pane-url
            value={url}
            placeholder="https://… or example.com"
            autocomplete="off"
            onInput={(e) => setUrl(e.currentTarget.value)}
          />
        </label>
      )}
      {!NO_DIR.includes(kind) && (
        <div class="add-pane-row">
          <span class="add-pane-label">Working directory</span>
          <div class="add-pane-directory"><span class="add-pane-dir" data-add-pane-dir title={theDir || undefined}>
            {dirApplies ? theDir || "home" : "home (on that machine)"}
          </span>
          <button
            class="add-pane-choose"
            disabled={!dirApplies}
            title={dirApplies ? "Choose a directory" : "The picker browses the active pane's machine"}
            onClick={() => anchor !== undefined && openPicker(client, anchor, false, setChosenDir)}
          >
            Choose…
          </button></div>
        </div>
      )}
      <div class="add-pane-row">
        <span class="add-pane-label" id="add-pane-place">
          Placement
        </span>
        <div class="add-pane-seg add-pane-placements" role="radiogroup" aria-labelledby="add-pane-place">
          {(["right", "down"] as const).map((p) => (
            <button key={p} role="radio" aria-checked={place === p} data-place={p} aria-label={p === "right" ? "Right" : "Down"} onClick={() => setPlace(p)}>
              <span class={`add-pane-placement-icon ${p}`} aria-hidden="true" /><span><strong>{p === "right" ? "Right" : "Down"}</strong><small>{p === "right" ? "Beside the active pane" : "Below the active pane"}</small></span>
            </button>
          ))}
        </div>
      </div>
      <div class="add-pane-row"><span class="add-pane-label">Layout preview</span><div class="add-pane-preview" aria-label={`New pane ${place === "right" ? "right of" : "below"} ${anchorName}`}><LayoutPreview node={tab.root} anchor={anchor} place={place} label={label} /></div></div>
      <p class="add-pane-dest" data-add-pane-destination>
        {destination}
        {kind === "agent" && <span class="add-pane-then"> (the agent dialog opens next)</span>}
        {(kind === "pr" || kind === "issue") && <span class="add-pane-then"> (it asks which {kind === "pr" ? "pull request" : "issue"} next)</span>}
        {kind === "conversation" && <span class="add-pane-then"> (the conversations open next, to pick one)</span>}
      </p>
      {error && (
        <p class="add-pane-error" role="alert" data-add-pane-error>
          {error}
        </p>
      )}
      </div>
    </SideSheet>
  );
}

/** Mirror the real split tree, showing the new split only at its anchor. */
function LayoutPreview({ node, anchor, place, label }: { node: Node; anchor: PaneId | undefined; place: Place; label: string }) {
  if (node.type === "pane") return node.pane === anchor ? (
    <div class={`add-pane-preview-split ${place === "right" ? "row" : "column"}`}>
      <span class="add-pane-preview-cell active">Active</span><span class="add-pane-preview-cell new">+ {label}</span>
    </div>
  ) : <span class="add-pane-preview-cell" />;
  return <div class={`add-pane-preview-split ${node.dir}`}>{node.children.map((child, i) => <div key={i} style={{ flex: `${child.weight} 1 0`, minWidth: 0, minHeight: 0, display: "flex" }}><LayoutPreview node={child.node} anchor={anchor} place={place} label={label} /></div>)}</div>;
}

