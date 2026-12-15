// Reply threads on a message (#106), the parts a room's messages carry: the
// footer under a message that has replies ("3 replies · last reply 5m
// ago", with the repliers' pictures, an agent's its mark: #2019), the tag on a reply sent to the
// channel, and the "Reply in thread" hook of the message tools (./msg-actions). The panel
// that reads a thread is ./thread-panel, the Threads view ./threads-view.

import "./threads.css";
import type { ChatMessage, ChatRoom } from "../proto";
import { usePlatformApi, type ChatNav } from "../platform-api";
import { agentFace } from "../agent-name";
import { MsgAvatar } from "./avatar";
import { useLedBoards } from "./project-boards";
import { isAgentRoom } from "./agent-rooms";
import { messageHooks } from "./msg-actions";
import { ago, footer, rootOf } from "./threads";
import { when } from "../time";
import { Count } from "../ui/state-chip";
import { ChevronIcon, ThreadIcon } from "../ui/icons";

// The hook can't ask for the page's nav: the room it's shown in registers
// it (`RoomBody`), and the hook opens the thread there.
let nav: ChatNav | null = null;
export function setThreadNav(n: ChatNav | null) {
  nav = n;
}

/** Whether a room's messages take replies in a thread: those a team's
 * people talk in, #agents and a board's channel among them (Arugula #1569).
 * An issue's or a run's comments are one flat list, as they are on GitHub;
 * an archive is read only. */
export function threads(room: ChatRoom): boolean {
  return room.kind === "channel" || room.kind === "dm" || room.kind === "pane" || room.kind === "session" || isAgentRoom(room);
}

/** Whether a message's replies show under it: in a room that takes them,
 * and in an issue's or a run's comments, where an agent answers a mention
 * in the comment's thread (read in a Thread panel over the page, as a
 * channel's are). No one starts a thread there. */
export function showsReplies(room: ChatRoom): boolean {
  return threads(room) || room.kind === "object";
}

messageHooks.thread = {
  run: ({ room, m }) => nav?.openRoom(room.id, undefined, rootOf(m)),
  when: ({ room, m }) => threads(room) && room.writable && m.deleted === null && m.imported === null,
};

/** Under a message that has replies: how many, the newest's age, who
 * replied, and what's new to me if I follow it. Opens the thread. */
export function ThreadFooter({ room, m }: { room: ChatRoom; m: ChatMessage }) {
  const { nav } = usePlatformApi();
  const led = useLedBoards();
  const t = m.thread;
  if (!t || !showsReplies(room)) return null;
  const unread = t.following ? t.unread : 0;
  return (
    <button
      type="button"
      class={`thread-footer${unread ? " unread" : ""}`}
      data-thread-footer={m.seq}
      title={`Open the thread. The newest reply was ${when(t.last)}`}
      onClick={() => nav.openRoom(room.id, undefined, m.seq)}
    >
      <span class="thread-footer-faces">
        {[...t.repliers].reverse().map((p) =>
          p.agent ? (
            <MsgAvatar key={`${p.account}/${p.agent.machine}/${p.agent.session ?? ""}`} who={`agent:${p.agent.machine}`} name={p.agent.machine_name || "agent"} account={p.account} agent={p.agent.machine} face={agentFace(p.agent, led)} />
          ) : (
            <MsgAvatar key={p.account} who={p.account} name={p.name || "someone"} account={p.account} />
          ),
        )}
      </span>
      <span class="thread-footer-count">{footer(t, Date.now())}</span>
      {unread > 0 && (
        <Count for={t.mentions ? "mention" : "you"} class="count-after" data-thread-unread>
          {t.mentions ? `@${unread}` : `${unread} new`}
        </Count>
      )}
      <span class="thread-footer-go" aria-hidden="true">
        <ChevronIcon dir="right" />
      </span>
    </button>
  );
}

/** On a reply that was sent to the channel too: that it is one, and a way
 * into its thread. In the thread itself it only says it was also sent. */
export function ReplyTag({ room, m, inThread }: { room: ChatRoom; m: ChatMessage; inThread: boolean }) {
  const { nav } = usePlatformApi();
  if (m.parent === undefined) return null;
  if (inThread) {
    return m.also ? (
      <span class="thread-tag reply-also" data-reply-also>
        Also sent to the channel
      </span>
    ) : null;
  }
  return (
    <button type="button" class="reply-link" data-reply-tag onClick={() => nav.openRoom(room.id, m.seq, m.parent)}>
      <ThreadIcon size="xs" /> Replied in a thread
    </button>
  );
}

/** "last 5m ago", for the Threads view's rows. */
export function lastAgo(at: number): string {
  return ago(at, Date.now());
}
