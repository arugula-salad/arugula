// What a room's agents are doing now (Arugula #2185), for the dot on an
// agent's message in every kind of room, a DM's too: working, idle or
// needing you. One read per room serves every message in it, while a dot
// in it is drawn and the page is shown: again every EVERY_MS, and soon
// after an agent's message arrives. Control asks the machines and keeps
// the answer a moment, so a room many people have open costs it one ask.

import type { ChatAgent, ChatThreadAgent, ChatThreadAgents, ChatThreadAgentState } from "../proto";
import { call, ChatError } from "../chat-store";
import { sessionSlug } from "./agents";

/** How often a room with a dot drawn asks again. */
const EVERY_MS = 15_000;
/** The least time between two asks for one room. */
const GAP_MS = 3_000;

type Room = { agents: ChatThreadAgent[]; at: number; asking: boolean; again?: ReturnType<typeof setTimeout>; every?: ReturnType<typeof setInterval>; dots: number };

class AgentsLive {
  private rooms = new Map<string, Room>();
  private listeners = new Set<() => void>();
  /** Control answered 404: one from before the route, asked no more. */
  private none = false;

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

  /** A dot in `room` is drawn: read it while one is. */
  watch(room: string): () => void {
    let r = this.rooms.get(room);
    if (!r) this.rooms.set(room, (r = { agents: [], at: 0, asking: false, dots: 0 }));
    if (r.dots++ === 0) {
      this.soon(room);
      r.every = setInterval(() => this.read(room), EVERY_MS);
    }
    return () => {
      if (--r.dots > 0) return;
      clearInterval(r.every);
      clearTimeout(r.again);
      r.again = undefined;
    };
  }

  /** Read `room` again soon: an agent's message came in. */
  soon(room: string) {
    const r = this.rooms.get(room);
    if (!r || r.again) return;
    r.again = setTimeout(
      () => {
        r.again = undefined;
        void this.read(room);
      },
      Math.max(0, r.at + GAP_MS - Date.now()),
    );
  }

  private async read(room: string) {
    const r = this.rooms.get(room);
    if (!r || !r.dots || r.asking || this.none || document.visibilityState !== "visible") return;
    r.asking = true;
    r.at = Date.now();
    try {
      const got = await call<ChatThreadAgents>("GET", `/api/chat/rooms/${encodeURIComponent(room)}/agents/live`);
      r.agents = got.agents ?? [];
      this.listeners.forEach((fn) => fn());
    } catch (e) {
      // A control from before this route: no states, and the dots stay
      // machines'. Anything else is kept as it was, for the next read.
      if (e instanceof ChatError && e.status === 404) this.none = true;
    } finally {
      r.asking = false;
    }
  }
}

export const agentsLive = new AgentsLive();
