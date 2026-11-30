// The fixture page for a machine that never answers (Arugula #1657): the
// real fleet, one machine reached through control's shared relay socket,
// which redial-backoff.spec.ts plays. `window.__fx.up(id)` is control's
// presence saying that machine is up. With `?own`, instead, a client of
// this page's own daemon (its `/ws`, which the spec plays too). No daemon
// or control is involved.

import { Client } from "../src/shell/client";
import { Fleet, type HostRef } from "../src/shell/fleet";

const mux = `ws://${location.host}/api/relay/m`;
const MACHINES = ["m_slow"];
const online = new Set<string>();

const own = new URLSearchParams(location.search).has("own");
if (own) new Client("").connect();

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
if (!own) {
  fleet.setHosts(hosts());
  fleet.start();
}

Object.assign(window, {
  __fx: {
    up(id: string) {
      online.add(id);
      fleet.setHosts(hosts());
    },
  },
});
