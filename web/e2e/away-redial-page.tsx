// The fixture page for machines control says are away (Arugula #1647): the
// real fleet, two machines reached through control's shared relay socket,
// which away-redial.spec.ts plays. `window.__fx.up(id)` is control's
// presence saying that machine is up. No daemon or control is involved.

import { Client } from "../src/shell/client";
import { Fleet, type HostRef } from "../src/shell/fleet";

const mux = `ws://${location.host}/api/relay/m`;
const MACHINES = ["m_asleep", "m_off"];
const online = new Set<string>();

const fleet = new Fleet(
  (h) =>
    new Client(
      `e2e:${h.id}`,
      {
        daemon: { id: h.id!, noise: "00".repeat(32) },
        direct: [],
        relay: `ws://${location.host}/api/relay/c/${h.id}`,
        mux,
        tokens: { token: async () => "tok" },
      },
      true,
    ),
);
const hosts = (): HostRef[] => MACHINES.map((id) => ({ name: id, id, transport: "control", status: online.has(id) ? "online" : "offline" }));
fleet.setHosts(hosts());
fleet.start();

declare global {
  interface Window {
    __fx: { up(id: string): void };
  }
}
window.__fx = {
  up(id) {
    online.add(id);
    fleet.setHosts(hosts());
  },
};
