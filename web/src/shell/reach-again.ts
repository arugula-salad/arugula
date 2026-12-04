// How a page brings its machines' clients back after a drop (Arugula
// #1647, #1657, #1874): the page shown again, back on a network, control's
// presence saying a machine is up, and a link gone quiet without closing.
// One path for Machines' client (./machines, ./ui/app) and the places'
// (app/machine-client.ts): the places' had a copy of its own that missed
// all but the network, so their shells stopped where Machines' came back.

import type { Client } from "./client";

/** Ask a quiet link to answer this often (M25)... */
export const HEARTBEAT_MS = 3000;
/** ...and drop one that hasn't answered in this long. */
export const ANSWER_MS = 3000;

/** The page shown again: each client that's down is dialed now, even one
 * control said was away, and a hosted box is woken for it, as opening it
 * does (`wake`). Back on a network: each backing off is tried now
 * (`retryNow`, Arugula #1657). The answer stops listening. */
export function redialOnReturn(clients: () => Iterable<Client>): () => void {
  const visible = () => {
    if (document.visibilityState === "visible") for (const c of clients()) c.wake();
  };
  const online = () => {
    for (const c of clients()) c.retryNow();
  };
  document.addEventListener("visibilitychange", visible);
  window.addEventListener("online", online);
  return () => {
    document.removeEventListener("visibilitychange", visible);
    window.removeEventListener("online", online);
  };
}

/** Where a page hears control's presence: its machines, online or not. */
export interface Presence {
  daemons: { id: string; online: boolean }[];
  subscribe(fn: () => void): () => void;
}

/** Control's presence says a machine is up again: its client, away or down
 * and backing off, is dialed once now (`presenceUp`, Arugula #1647). */
export function redialOnPresence(source: Presence, clients: () => Iterable<Client>): () => void {
  let up = new Set<string>();
  return source.subscribe(() => {
    const was = up;
    up = new Set(source.daemons.filter((d) => d.online).map((d) => d.id));
    for (const c of clients()) {
      const id = c.e2e?.daemon.id;
      if (id && up.has(id) && !was.has(id)) c.presenceUp();
    }
  });
}

/** Every second, a link gone quiet without closing (a laptop that slept,
 * a network that changed under a socket still open) is asked to answer and
 * dropped when it doesn't, then dialed again as after any drop
 * (`keepAlive`, M25); so is one far behind (#713). The answer stops it. */
export function dropQuietLinks(clients: () => Iterable<Client>): () => void {
  const timer = window.setInterval(() => {
    const now = Date.now();
    for (const c of clients()) c.keepAlive(now, HEARTBEAT_MS, ANSWER_MS);
  }, 1000);
  return () => clearInterval(timer);
}
