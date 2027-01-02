// The chief of staff's strip (One layout, Arugula #2466): a slim row at
// the top of every work section's agent column (kit/work-frame.tsx), and
// on a phone at the top of the screen. ✦, its name and how it stands, its
// newest line in the staff room (brighter while unread) and a badge for its
// own asks that wait on you (the project's Inbox). A click opens its
// conversation in the column, in place, the same conversation as
// everywhere; open, it says who a click goes back to. With nobody else in
// charge it heads the column over that conversation, and never closes.

import { useEffect } from "preact/hooks";
import { chat } from "../shared/chat-store";
import { ChiefState, useChiefLive } from "../shared/chat/chief-live";
import { isStaffRoom } from "../shared/chat/agent-rooms";
import { chiefAsks, chiefLine } from "../shared/chief-strip";
import { Row } from "../shared/kit/row";
import { Surface } from "../shared/kit/surface";
import type { ChiefStripProps } from "../shared/kit/work-frame";
import { Count } from "../shared/ui/state-chip";
import { useSubscribe } from "../shared/ui/hooks";
import { useProjectInbox } from "./inbox";
import { PERSONAL, ownerKey } from "./owners";
import { session } from "./session";

export function ChiefStrip({ project, open, fills, back, onToggle }: ChiefStripProps) {
  useSubscribe((fn) => chat.subscribe(fn));
  useSubscribe((fn) => session.subscribe(fn));
  const p = session.project(project);
  const personal = p !== undefined && ownerKey(p) === PERSONAL;
  const room = chat.rooms.find((r) => isStaffRoom(r, project, personal)) ?? null;
  // Its newest page, once, for its line (the stream keeps it new).
  useEffect(() => {
    if (room && chat.on) void chat.load(room.id).catch(() => {});
  }, [room?.id, chat.on]);
  const line = room ? chiefLine(chat.messages(room.id)?.list) : null;
  const asks = chiefAsks(useProjectInbox(project)?.items, project, session.me?.account);
  const live = useChiefLive(project);
  const unread = !!room && room.unread > 0;
  const state = fills ? "fill" : open ? "open" : "shut";
  // Shut, its newest line; open over whoever is in charge, who a click goes back to.
  const said = open ? (
    !fills && back && <span class="chief-strip-line" data-chief-back>Back to {back}</span>
  ) : (
    line && (
      <span class={unread ? "chief-strip-line is-new" : "chief-strip-line"} data-chief-line={line.seq} data-chief-new={unread || undefined}>
        {line.text}
      </span>
    )
  );
  // A kit row on a section, as the panel under it is (panels flat): the whole row is its button, but where it fills the column.
  return (
    <Surface kind="section" class="chief-strip" data-chief-strip={state} data-chief-live={live}>
      <Row
        kind={open && !fills ? "selected" : "plain"}
        mark={
          <span class="k-chief" aria-hidden="true">
            ✦
          </span>
        }
        title={
          <>
            <b>Chief of staff</b> {said}
          </>
        }
        meta={[
          <ChiefState key="s" live={live} />,
          asks > 0 ? (
            <Count key="n" for="you" title={`${asks} ${asks === 1 ? "ask" : "asks"} from your chief of staff`} data-chief-asks={asks}>
              {asks}
            </Count>
          ) : null,
        ]}
        open={fills ? undefined : open}
        onClick={fills ? undefined : onToggle}
        line={{ title: fills ? undefined : open ? (back ? `Back to ${back}` : undefined) : line ? `${line.text}\n\nTalk to your chief of staff (s)` : "Talk to your chief of staff (s)" }}
        data-chief-strip-toggle={fills ? undefined : ""}
      />
    </Surface>
  );
}
