// A chat room as a pane (Arugula #1522): #agents or a board's channel
// beside a board's lanes, as its place layout keeps it (a `room` pane, its
// `ref` the room's id). The pane is Chat's own room, pinned: its messages,
// threads in place (#1603: the pane keeps its own route, as Machines' chat
// block does), tags and composer. + Pane offers #agents and a board's
// channel (`roomChoices`), and `g a` opens #agents beside a board.

import { useMemo, useRef, useState } from "preact/hooks";
import { chat } from "../chat-store";
import type { LayoutNewPane } from "../proto";
import { control } from "../controls";
import { PlatformApiContext, usePlatformApi, type PlatformApi } from "../platform-api";
import { useBinding } from "../keys";
import { usePhone, useSubscribe } from "../ui/hooks";
import { useBackCloses } from "../ui/back-closes";
import { ChatApp } from "./app";
import type { ChatRoute } from "./route";
import { isAgentsRoom } from "./agent-rooms";
import { loudness, type Loudness } from "./unread";

/** Whether a pane is a room: its kind, or (from a control that keeps no
 * `room` kind yet) a room's id for its ref. */
export const isRoomPane = (p: { kind: string; ref: string }) => p.kind === "room" || /^(ob|ch)_[0-9a-f]{8,32}$/.test(p.ref);

/** The room, drawn as a pane: one room, no sidebar, the narrow layout. */
export function RoomPane({ room }: { room: string }) {
  const base = usePlatformApi();
  // Where the pane is: the room, or one of its threads. Another room is Chat's page.
  const [at, setAt] = useState<ChatRoute>({ room });
  // On a phone, Back shuts a thread open here before it leaves the page (Arugula #1609).
  useBackCloses(usePhone() && at.room === room && at.thread !== undefined, () => setAt({ room }));
  const api = useMemo<PlatformApi>(
    () => ({ ...base, nav: { ...base.nav, openRoom: (r, msg, thread) => (r === room ? setAt({ room, msg, thread }) : base.nav.openRoom(r, msg, thread)) } }),
    [base, room],
  );
  return (
    <div class="chat-room-pane" data-room-pane={room}>
      <PlatformApiContext.Provider value={api}>
        <ChatApp route={at.room === room ? at : { room }} fit={{ pinned: true, narrow: true, scoped: true }} />
      </PlatformApiContext.Provider>
    </div>
  );
}

const pane = (room: string, title: string): LayoutNewPane => ({ kind: "room", ref: room, title, machine: null, state: null });

/** + Pane's rooms (#1589): #agents once the project has it, and (on a board) the board's channel, made the first time it's opened. */
export function roomChoices(project: string, board?: { id: string; title: string }): { id: string; label: string; pane: LayoutNewPane | (() => Promise<LayoutNewPane | null>); unread?: Loudness }[] {
  if (!chat.on) return [];
  const agents = chat.rooms.find((r) => isAgentsRoom(r, project));
  const channel = board && chat.rooms.find((r) => r.kind === "object" && r.target === board.id);
  return [
    ...(agents ? [{ id: "agents", label: "#agents", pane: pane(agents.id, "#agents"), unread: loudness(agents) }] : []),
    ...(board ? [{ id: "channel", label: `#${board.title}`, pane: () => chat.openObject(board.id).then((r) => pane(r.id, `#${board.title}`), () => null), unread: channel ? loudness(channel) : undefined }] : []),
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
