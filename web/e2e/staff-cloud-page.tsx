// The fixture page for the chief of staff's Start when the reader's only
// machine is a Cloud workspace (Arugula #2198): the tab's StaffStart over a
// stand-in fleet listing one hosted machine, `ws`, of project `prj_1`.
// `window.__fx.set(state)` moves its box (connected, asleep); what it's
// asked over its connection goes in `window.__fx.asked`. Control's routes
// (grants, the staff room, the workspace's open) are the spec's. No daemon
// or control is involved.

import { render } from "preact";
import { StaffStart } from "../src/app/panel-staff";
import type { Fleet } from "../src/shell/fleet";

const listeners = new Set<() => void>();
let state = "connected";
const asked: unknown[] = [];
const fleet = {
  get list() {
    return [{ name: "ws", id: "m_ws", state, hosted: true, transport: "relay", lastSeen: null, summary: null, path: null }];
  },
  subscribe(fn: () => void) {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  },
  clientOf: () => ({ features: { chief_of_staff: true } }),
  async request(host: string, method: string, path: string, body: unknown) {
    asked.push({ host, method, path, body });
    const v = { content: [{ type: "text", text: "Started an agent in %9" }], structuredContent: { block: 9 } };
    return { ok: true, status: 200, json: async () => v };
  },
} as unknown as Fleet;

declare global {
  interface Window {
    __fx: { set(s: string): void; asked: unknown[] };
  }
}
window.__fx = {
  set(s) {
    state = s;
    for (const fn of [...listeners]) fn();
  },
  asked,
};

render(
  <StaffStart project="prj_1" fleet={fleet} hostedIn={(id) => (id === "m_ws" ? "prj_1" : undefined)} workspaceOf={(id) => (id === "m_ws" ? { project: "prj_1", workspace: "hw_1" } : undefined)} />,
  document.getElementById("root")!,
);
