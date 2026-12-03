// The fixture page for a place's client to a machine control says is away
// (Arugula #1874): a pane held as the Overview and a board's drawer hold
// one (app/machine-client.ts), through control's shared relay socket, which
// place-redial.spec.ts plays. `window.__fx.up()` is control's presence
// saying the machine is up. No daemon or control is involved.

import { render } from "preact";
import { useLive } from "../src/app/machine-client";
import type { AppSession } from "../src/app/session";

const ID = "m_off";
const listeners = new Set<() => void>();
const session = {
  phase: "ready",
  reachable: true,
  daemons: [{ id: ID, online: false }],
  start: () => () => {},
  subscribe(fn: () => void) {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  },
  target: (id: string) => ({
    daemon: { id, noise: "00".repeat(32) },
    direct: [],
    relay: `ws://${location.host}/api/relay/c/${id}`,
    mux: `ws://${location.host}/api/relay/m`,
    tokens: { token: async () => "tok" },
  }),
} as unknown as AppSession;

function Place() {
  const c = useLive(ID, { session });
  return <p data-place>{c === null || c === "unreachable" ? String(c) : c.connected ? "connected" : c.away ? `away: ${c.away}` : "down"}</p>;
}

render(<Place />, document.body);

declare global {
  interface Window {
    __fx: { up(): void };
  }
}
window.__fx = {
  up() {
    session.daemons = [{ id: ID, online: true }] as AppSession["daemons"];
    for (const fn of [...listeners]) fn();
  },
};
