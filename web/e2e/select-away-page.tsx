// The fixture page for picking a machine control said was away (Arugula
// #1647): the real machine list and shown machine's client, as control's
// page has them, from a stand-in for control's session that lists one
// machine, online. Nothing is shown yet, so the client is the first
// listed's. Its dials go through control's shared relay socket, which
// select-away.spec.ts plays. `window.__fx.select(name)` picks a machine as
// the page does, `refresh()` is the list coming again unchanged, and
// `away()` what the client heard. No daemon or control is involved.

import { directory } from "../src/shell/hosts";
import { followSource, Machines, type MachineSource } from "../src/shell/machines";

const mux = `ws://${location.host}/api/relay/m`;
const listeners = new Set<() => void>();
const source = {
  phase: "ready",
  stale: false,
  teams: [],
  login: "me",
  daemons: [{ id: "m_mac", name: "mac", urls: [], online: true, last_seen: Date.now() }],
  subscribe(fn: () => void) {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  },
  target: (id: string) => ({
    daemon: { id, noise: "00".repeat(32) },
    direct: [],
    relay: `ws://${location.host}/api/relay/c/${id}`,
    mux,
    tokens: { token: async () => "tok" },
  }),
} as unknown as MachineSource;
const emit = () => {
  for (const fn of [...listeners]) fn();
};

// As the app's page boots (app/machine-page.tsx): control's list first,
// then the machines, whose client is the first one listed's, then the
// list again (control's next refresh), then the client dials.
followSource(source);
emit();
const machines = new Machines(source);
machines.followDirectory();
machines.onSwap(() => machines.client.connect());
emit();
machines.client.connect();

declare global {
  interface Window {
    __fx: { select(name: string): void; refresh(): void; away(): string | null };
  }
}
window.__fx = {
  select: (name) => directory.select(name),
  refresh: emit,
  away: () => machines.client.away,
};
