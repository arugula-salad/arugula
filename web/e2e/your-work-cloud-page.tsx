// The fixture page for Your work on the Overview with a Cloud workspace of
// the reader's (Arugula #2208): YourWork over a stand-in fleet listing a
// laptop, `mini`, and a hosted machine, `ws`, of project `prj_1`
// (workspace `hw_1`), each with one conversation. `?only=ws` lists the box
// alone, `&asleep` with its box paused from the start. `window.__fx.set(state)` moves its box (connected, asleep); what
// each machine is asked goes in `window.__fx.asked`, the pane Your work
// shows in `window.__fx.shown` and what it counts in `window.__fx.counted`.
// Control's route (the workspace's open) is the spec's. No daemon or
// control is involved.

import { render } from "preact";
import "../src/shared/style.css";
import { YourWork, type Conversation } from "../src/shell/ui/conversations";
import type { Fleet } from "../src/shell/fleet";

const listeners = new Set<() => void>();
const params = new URLSearchParams(location.search);
let state = params.has("asleep") ? "asleep" : "connected";
const asked: { host: string; method: string; path: string; body?: unknown }[] = [];
const shown: { host: string; pane: number }[] = [];
const counted: (number | null)[] = [];
const hosts = params.get("only") === "ws" ? ["ws"] : ["mini", "ws"];

const conv = (id: string, cwd: string, prompt: string, ago: number): Conversation => ({
  id, cwd, cwd_exists: true, branch: "main", agent: "claude", source: "terminal", title: prompt,
  first_prompt: prompt, updated_ms: Date.now() - ago * 60_000, archived: false, block: null,
});
const lists: Record<string, Conversation[]> = {
  mini: [conv("c-mini", "/Users/sam/ledgerly", "Add a --dry-run flag to bin/reconcile", 30)],
  ws: [conv("c-ws", "/home/arugula/tiny-kv", "Implement leveled compaction", 3)],
};
const of = (name: string) => ({ name, id: `m_${name}`, state: name === "ws" ? state : "connected", hosted: name === "ws", transport: "relay", lastSeen: null, summary: null, path: null });
const fleet = {
  get list() {
    return hosts.map(of);
  },
  host: (name: string) => (hosts.includes(name) ? of(name) : undefined),
  panes: [],
  subscribe(fn: () => void) {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  },
  async request(host: string, method: string, path: string, body?: unknown) {
    asked.push({ host, method, path, ...(body === undefined ? {} : { body }) });
    const v = path.startsWith("/api/conversations/continue") ? { conversation: (body as { id: string }).id, pane: 7, cwd: "", folder_gone: false } : { conversations: lists[host] ?? [], folded: false, hidden: [] };
    return { ok: true, status: 200, json: async () => v };
  },
} as unknown as Fleet;

declare global {
  interface Window {
    __fx: { set(s: string): void; asked: typeof asked; shown: typeof shown; counted: typeof counted };
  }
}
window.__fx = {
  set(s) {
    state = s;
    for (const fn of [...listeners]) fn();
  },
  asked,
  shown,
  counted,
};

render(
  <section data-ov-your-work>
    <YourWork
      on={{
        fleet,
        hosts,
        show: (host, pane) => shown.push({ host, pane }),
        toast: () => {},
        counted: (n) => counted.push(n),
        workspaceOf: (h) => (h === "ws" ? { project: "prj_1", workspace: "hw_1" } : undefined),
      }}
    />
  </section>,
  document.getElementById("root")!,
);
