// What the agent panel (./panel.tsx) shows in a tab, and the key a tab goes
// by: kept apart from the component so the page and its tests can name a
// tab without drawing one. Run with `node --experimental-strip-types`.

import { chiefProject } from "../chief-of-staff.ts";

/** A tab's target: an agent's session on a machine (by the machine's id, as
 * `fleet.hostById` takes it), or a chat room, or one message's reply thread
 * in it (`parent`, its seq). */
export type PanelTarget =
  | {
      kind: "agent";
      role: "lead" | "worker" | "agent";
      machine: string;
      session?: string;
      pane?: number;
      board?: string;
      row?: string;
      title?: string;
      /** The tab's words, where the place names it (a board's "Lead 🔒"). */
      label?: string;
      /** A line over its transcript ("Also leads: …"). */
      note?: string;
    }
  | {
      kind: "thread";
      room: string;
      parent?: number;
      title: string;
      /** Its box takes focus once it opens: the place opened it to write in (Tell a board, Arugula #1819). */
      autofocus?: boolean;
    };

/** `agent:<machine>:<session|%pane>` or `thread:<room>[:<parent>]`. */
export const panelKey = (t: PanelTarget): string =>
  t.kind === "agent" ? `agent:${t.machine}:${t.session ?? `%${t.pane ?? ""}`}` : `thread:${t.room}${t.parent !== undefined ? `:${t.parent}` : ""}`;

/** The chief of staff's tab, the panel's first: the key `onPick` is given for it. */
export const CHIEF_KEY = "chief";

/** Whether `t` is `project`'s chief of staff (Arugula #1856): by its
 * session's name, else the session's in its pane (`paneSession`), else its
 * title, each by the project's character row first (Arugula #1908). Its tab is the chief of staff's, which follows the staff room's
 * lead, so what one put up (an item, a link, a Needs you row) opens the
 * block that leads now, never an ended one of its name. */
export const chiefTarget = (t: PanelTarget, project: string, paneSession?: string | null): boolean =>
  t.kind === "agent" && [t.session, paneSession, t.title].some((n) => chiefProject(n) === project);
