// A deploy's state and when approval was asked for, as the platform's card
// and Control's prompt both say them. The state is the kit's mark and its
// words (Arugula #1629). When approval was asked for and how long it has
// waited (#333): "asked 3h ago · waiting 3h" on a deploy waiting for an
// owner; once it isn't waiting, only when it was asked.

import { deployStateText, waitedText } from "../deploys";
import { StateMark, type State } from "../kit/state-mark";
import { Time } from "./time";

/** A deploy's state's mark: waiting (for its approval or its driver),
 * being applied, applied, failed; the rest never applied. */
const MARK: Record<string, State> = { planned: "waits", pending: "waits", approved: "waits", running: "working", succeeded: "done", failed: "failing" };

/** A deploy's state as its mark and its words, wherever it shows (UI audit
 * #183). */
export const DeployState = ({ state }: { state: string }) => (
  <span class="deploy-state" data-deploy-state-chip={state}>
    <StateMark state={MARK[state] ?? "idle"} word={deployStateText(state)} />
  </span>
);

export function DeployAsked({ at, waiting }: { at: number | null | undefined; waiting: boolean }) {
  if (!at) return null;
  return (
    <span class="deploy-asked m-meta" data-deploy-asked>
      asked <Time at={at} />
      {waiting ? ` · waiting ${waitedText(at)}` : ""}
    </span>
  );
}
