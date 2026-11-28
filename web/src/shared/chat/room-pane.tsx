// A chat room as a pane (Arugula #1522): #agents or a board's channel
// beside a board's lanes, as its place layout keeps it (a `room` pane, its
// `ref` the room's id). The pane is Chat's own room, pinned: its messages,
// threads in place, tags and composer. + Pane offers #agents and a board's
// channel (`roomChoices`), and `g a` opens #agents beside a board.

import { useRef } from "preact/hooks";
import { chat } from "../chat-store";
import type { LayoutNewPane } from "../proto";
import { control } from "../controls";
import { useBinding } from "../keys";
import { useSubscribe } from "../ui/hooks";
import { ChatApp } from "./app";
import { isAgentsRoom } from "./agent-rooms";

/** Whether a pane is a room: its kind, or (from a control that keeps no
 * `room` kind yet) a room's id for its ref. */
export const isRoomPane = (p: { kind: string; ref: string }) => p.kind === "room" || /^(ob|ch)_[0-9a-f]{8,32}$/.test(p.ref);

/** The room, drawn as a pane: one room, no sidebar, the narrow layout. */
export function RoomPane({ room }: { room: string }) {
  return (
    <div class="chat-room-pane" data-room-pane={room}>
      <ChatApp route={{ room }} fit={{ pinned: true, narrow: true, scoped: true }} />
    </div>
  );
}

const pane = (room: string, title: string): LayoutNewPane => ({ kind: "room", ref: room, title, machine: null, state: null });

/** The project's #agents as a pane, once chat lists it. */
export function agentsPane(project: string): LayoutNewPane | null {
  const agents = chat.on ? chat.rooms.find((r) => isAgentsRoom(r, project)) : undefined;
  return agents ? pane(agents.id, "#agents") : null;
}

/** + Pane's rooms (#1589): #agents once the project has it, and (on a board) the board's channel, made the first time it's opened. */
export function roomChoices(project: string, board?: { id: string; title: string }): { id: string; label: string; pane: LayoutNewPane | (() => Promise<LayoutNewPane | null>) }[] {
  if (!chat.on) return [];
  const agents = agentsPane(project);
  return [
    ...(agents ? [{ id: "agents", label: "#agents", pane: agents }] : []),
    ...(board ? [{ id: "channel", label: `#${board.title}`, pane: () => chat.openObject(board.id).then((r) => pane(r.id, `#${board.title}`), () => null) }] : []),
  ];
}

/** On a board, `g a`: #agents beside it. Draws nothing. */
export function AgentsPaneKey({ project, show }: { project: string; show: (p: LayoutNewPane) => void }) {
  useSubscribe((fn) => chat.subscribe(fn));
  const agents = chat.on ? chat.rooms.find((r) => isAgentsRoom(r, project)) : undefined;
  const latest = useRef(show);
  latest.current = show;
  useBinding(agents ? { ...control("board.agents-pane"), run: () => latest.current(pane(agents.id, "#agents")) } : null, [agents?.id]);
  return null;
}
