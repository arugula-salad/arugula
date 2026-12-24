// What the MCP sign-in strip shows (Arugula #2414): a server the agent
// asked to sign in to, or one signing in, always, each on its line; the
// others not hidden on this machine, under one line until opened. Pure,
// for its test.

import type { PaneId } from "../../shared/proto";

export interface StripServer {
  name: string;
  /** Hidden on the agent's machine, from every block. */
  hidden?: boolean;
  /** The agent asked to sign in to it (Claude Code's sign-in stub). */
  needed?: boolean;
  /** `needs` until Sign in. */
  phase?: string;
}

export interface StripRows<T> {
  /** Shown whatever: the agent needs them, or they're signing in. */
  needed: T[];
  /** Under the strip's one line. */
  rest: T[];
  /** How many are hidden (and not needed). */
  hidden: number;
}

export function stripRows<T extends StripServer>(servers: T[]): StripRows<T> {
  const always = (s: T) => !!s.needed || (s.phase ?? "needs") !== "needs";
  return {
    needed: servers.filter(always),
    rest: servers.filter((s) => !always(s) && !s.hidden),
    hidden: servers.filter((s) => !always(s) && s.hidden).length,
  };
}

/** The strip's line: "19 servers need sign-in". */
export function stripLine(n: number): string {
  return n === 1 ? "1 server needs sign-in" : `${n} servers need sign-in`;
}

/** By block, how many of its servers are hidden: the pane menu offers to
 * show them again. */
export const hiddenSignIns = new Map<PaneId, number>();
