// A call's item in its room (Arugula #2219): one message per call, which
// Arugula posts when someone joins a call nobody is on. While the call is
// on it says so, with who's on it now (the room's word, `room.call`) and
// a Join; once it ended, how long it ran, who was on it and its summary
// (`./call-summary`). What the call posted (its transcript, its talker's
// hand-offs and notes, its summary) is in the item's thread, not loose in
// the room: control puts it there, whichever machine posts it.

import type { ChatMessage, ChatRoom, ChatCall } from "../proto";
import { Surface } from "../kit/surface";
import { StateMark } from "../kit/state-mark";
import { Button } from "../kit/button";
import { Time } from "../ui/time";
import { joinCall } from "./call";
import { useInCall } from "./call-bar";
import { CallSummaryBody } from "./call-summary";
import { callItemHeading, callItemOn } from "./call-summary-words";
import { ThreadFooter } from "./thread-ui";

/** A `call` message's body, in place of its words. */
export function CallItemMessage({ room, m, call, inThread }: { room: ChatRoom; m: ChatMessage; call: ChatCall; inThread: boolean }) {
  const on = callItemOn(call);
  const here = useInCall(room.id);
  const heading = callItemHeading(call, room.call);
  return (
    <div class="thread-msg first call-item" data-msg={m.seq} data-call-item={m.seq} data-call-item-on={on ? "" : undefined}>
      <div class="msg-gutter" />
      <div class="msg-body">
        <Surface kind="card" as="article" aria-label="Call">
          <p class="call-item-head">
            <StateMark state={on ? "working" : "done"} word={on ? "live" : "ended"} /> <strong data-call-item-heading>{heading}</strong> · <Time at={call.ended_at ?? call.started_at} />
          </p>
          {on && !here && room.call && (
            <div class="k-row-actions">
              <Button kind="primary" onClick={() => void joinCall(room.id)} data-call-item-join>
                Join
              </Button>
            </div>
          )}
          {m.summary && call.summary != null && <CallSummaryBody room={room} m={m} s={m.summary} seq={call.summary} thread={m.seq} inside />}
        </Surface>
        {!inThread && <ThreadFooter room={room} m={m} />}
      </div>
    </div>
  );
}
