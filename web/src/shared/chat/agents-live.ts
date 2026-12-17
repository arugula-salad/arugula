// What a room's agents are doing now (Arugula #2185), for the dot on an
// agent's message in every kind of room, a DM's too: working, idle or
// needing you. One read per room serves every message in it. It's read
// when a dot in it is first drawn, and again on events, never on a timer:
// control's `agents` when a machine whose dots the page shows reports a
// change (the stream hears it for those machines alone: `showAgents`), a
// new agent's message (its dot mounting), the page shown again, and a
// resync. Control keeps the answer a moment per room, and `since` says
// none from before the change it heard. A thread's strip hears the same
// events for its own machines (`hear`, Arugula #2286).

import type { ChatAgent, ChatLive, ChatOpenAgent, ChatThreadAgent, ChatThreadAgents, ChatThreadAgentState } from "../proto";
import { call, chat, ChatError } from "../chat-store";
import { sessionSlug } from "./agents";

/** The least time between two reads of one room. */
const GAP_MS = 1_000;

type Room = {
  agents: ChatThreadAgent[];
  /** When the last read began. */
  at: number;
  asking: boolean;
  again?: ReturnType<typeof setTimeout>;
  /** The newest change heard that the next read must be from after (ms). */
  since: number;
  /** The machines whose dots are drawn in it, each with how many. */
  dots: Map<string, number>;
};

/** One that hears a room's machines' changes without drawing dots: a
 * thread's strip (Arugula #2286). `heard` gets the change's `at` (ms), or 0
 * for a resync or the page shown again. */
type Hearer = { room: string; machines: string[]; heard: (at: number) => void };

class AgentsLive {
  private rooms = new Map<string, Room>();
  private hearers = new Set<Hearer>();
  private listeners = new Set<() => void>();
  /** Control answered 404: one from before the route, asked no more. */
  private none = false;
  private hooked = false;

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => void this.listeners.delete(fn);
  }

  /** What `agent` (a message's) is doing in `room`; null when control
   * hasn't said, or doesn't know: the dot shows its machine instead. */
  of(room: string, agent: ChatAgent): ChatThreadAgentState | null {
    const slug = sessionSlug(agent.session ?? "");
    const a = this.rooms.get(room)?.agents.find((a) => a.id === agent.machine && !a.hosted && sessionSlug(a.name) === slug);
    return a && a.state !== "unknown" ? a.state : null;
  }

  /** A dot for `machine`'s agent in `room` is drawn: read it while one is,
   * and hear its machine's changes. Each one drawn reads again soon: a new
   * message may say it's done. */
  watch(room: string, machine: string): () => void {
    this.hook();
    let r = this.rooms.get(room);
    if (!r) this.rooms.set(room, (r = { agents: [], at: 0, asking: false, since: 0, dots: new Map() }));
    const was = r.dots.get(machine) ?? 0;
    r.dots.set(machine, was + 1);
    if (!was) this.tell();
    this.soon(room);
    return () => {
      const n = (r.dots.get(machine) ?? 1) - 1;
      if (n > 0) return void r.dots.set(machine, n);
      r.dots.delete(machine);
      this.tell();
      if (r.dots.size) return;
      clearTimeout(r.again);
      this.rooms.delete(room);
    };
  }

  /** Hear `machines`' changes in `room` (Arugula #2286: a thread's strip
   * reads itself again on them): the stream is told of them as of a dot's. */
  hear(room: string, machines: string[], heard: (at: number) => void): () => void {
    this.hook();
    const h: Hearer = { room, machines, heard };
    this.hearers.add(h);
    if (machines.length) this.tell();
    return () => {
      this.hearers.delete(h);
      if (machines.length) this.tell();
    };
  }

  /** Read `room` again soon, from after `since` (ms) when a change was heard. */
  soon(room: string, since = 0) {
    const r = this.rooms.get(room);
    if (!r) return;
    r.since = Math.max(r.since, since);
    if (r.again) return;
    r.again = setTimeout(
      () => {
        r.again = undefined;
        void this.read(room);
      },
      Math.max(0, r.at + GAP_MS - Date.now()),
    );
  }

  /** The stream's events: a machine's agents changed, the page missed
   * some, or it's shown again. */
  private hook() {
    if (this.hooked) return;
    this.hooked = true;
    chat.onLive((ev: ChatLive) => {
      if (ev.type === "agents") {
        for (const [room, r] of this.rooms) if (r.dots.has(ev.machine)) this.soon(room, ev.at);
        for (const h of [...this.hearers]) if (h.machines.includes(ev.machine)) h.heard(ev.at);
      } else if (ev.type === "resync") this.all();
    });
    document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && this.all());
  }

  private all() {
    for (const room of this.rooms.keys()) this.soon(room);
    for (const h of [...this.hearers]) h.heard(0);
  }

  /** Tell control which machines' dots are drawn, or a strip shows, room
   * by room. */
  private tell() {
    const pairs: ChatOpenAgent[] = [];
    const add = (room: string, machine: string) => {
      if (!pairs.some((p) => p.room === room && p.machine === machine)) pairs.push({ room, machine });
    };
    for (const [room, r] of this.rooms) for (const machine of r.dots.keys()) add(room, machine);
    for (const h of this.hearers) for (const machine of h.machines) add(h.room, machine);
    chat.showAgents(pairs);
  }

  private async read(room: string) {
    const r = this.rooms.get(room);
    if (!r || r.asking || this.none || document.visibilityState !== "visible") return;
    r.asking = true;
    r.at = Date.now();
    const since = r.since;
    try {
      const got = await call<ChatThreadAgents>("GET", `/api/chat/rooms/${encodeURIComponent(room)}/agents/live${since ? `?since=${since}` : ""}`);
      r.agents = got.agents ?? [];
      this.listeners.forEach((fn) => fn());
    } catch (e) {
      // A control from before this route: no states, and the dots stay
      // machines'. Anything else is kept as it was, for the next event.
      if (e instanceof ChatError && e.status === 404) this.none = true;
    } finally {
      r.asking = false;
      // A change heard while it was out: read again.
      if (r.since > since) this.soon(room);
    }
  }
}

export const agentsLive = new AgentsLive();
