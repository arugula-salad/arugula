// How the chief of staff stands, in its room's head and its row in chat
// (Arugula #1880), as the agent panel's head says it (#1342, #1765): the
// page's `chiefLive` reads its machines, and a page without it shows
// nothing. The head carries it as `data-chief-live`, which lights it
// while it works (kit.css), and both say it with a mark.

import { useEffect, useState } from "preact/hooks";
import { chiefMark, type ChiefLive } from "../chief-of-staff";
import { Mark, StateMark } from "../kit/state-mark";
import { usePlatformApi } from "../platform-api";

/** How `project`'s chief of staff stands; undefined while unknown, or on a
 * page that can't tell. Re-renders only when it changes. */
export function useChiefLive(project: string | null | undefined): ChiefLive | undefined {
  const api = usePlatformApi();
  const read = () => (project ? api.chiefLive?.of(project, api.projectName) : undefined);
  const [live, setLive] = useState(read);
  useEffect(() => {
    if (!project || !api.chiefLive) return;
    return api.chiefLive.watch(() => setLive(read()));
  }, [project, api.chiefLive]);
  return live;
}

/** Its state in the staff room's head: the mark and its word, what it
 * means for a message as the tooltip. */
export function ChiefState({ live }: { live: ChiefLive | undefined }) {
  const { state, word, hint } = live ? chiefMark(live) : {};
  return state ? (
    <span title={hint} data-chief-state>
      <StateMark state={state} word={word} />
    </span>
  ) : null;
}

/** Its row in the rooms list: ◉ while it works, the head saying it in
 * words; asleep, the row's ✦ goes faint (kit.css). */
export function ChiefRowMark({ project }: { project: string | null | undefined }) {
  const live = useChiefLive(project);
  return live ? (
    <span title={live === "working" ? "working" : undefined} data-chief-live={live}>
      {live === "working" && <Mark state="working" />}
    </span>
  ) : null;
}
