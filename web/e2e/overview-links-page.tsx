// The fixture page for a page that only lists machines (Arugula #1658):
// the app's machines booted as app/machine-page.tsx boots them for the
// Overview, from a stand-in for the app's session that lists a hosted
// machine, asleep, first, and another machine, away. Their dials go
// through control's shared relay socket, which overview-links.spec.ts
// plays. `window.__fx.show()` is a machine's page shown. No daemon or
// control is involved.

import { boot } from "../src/app/machine-page";
import type { AppSession } from "../src/app/session";

const mux = `ws://${location.host}/api/relay/m`;
const listeners = new Set<() => void>();
const session = {
  phase: "ready",
  reachable: true,
  stale: false,
  teams: [],
  login: "me",
  daemons: [
    { id: "m_box", name: "box", urls: [], online: false, hosted: { project: "p" }, last_seen: Date.now() },
    { id: "m_mac", name: "mac", urls: [], online: false, last_seen: Date.now() },
  ],
  // As the session's first answer: control's list, before the machines.
  start: () => emit(),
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
} as unknown as AppSession;
const emit = () => {
  for (const fn of [...listeners]) fn();
};

declare global {
  interface Window {
    __fx: { booted: boolean; shown(): string; show(): void };
  }
}
window.__fx = { booted: false, shown: () => "", show() {} };
void boot(session).then((b) => {
  // Control's next refresh, unchanged.
  emit();
  window.__fx = {
    booted: true,
    shown: () => b.machines.client.e2e?.daemon.id ?? "",
    show: () => void b.show(),
  };
});
