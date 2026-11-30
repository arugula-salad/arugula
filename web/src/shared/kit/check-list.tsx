// CheckList (kit, Arugula #1629): a pull request's or a run's checks, as
// rows: each its state's mark and word, its name (an id, so mono) linking
// to its run, and "optional" when its failure doesn't block. What failed
// comes first, then what asks for action, what's running, what waits, and
// last what passed, folded behind one row ("25 passed") while anything
// else is there. A state is never colour alone: the mark and the word say it.

import { useState } from "preact/hooks";
import { Row } from "./row";
import type { State } from "./state-mark";
import "./kit.css";

export interface Check {
  name: string;
  /** The forge's state: queued, running, success, failure, cancelled,
   * skipped, neutral, action_required or manual. */
  state: string;
  url?: string | null;
  description?: string | null;
  /** Its failure doesn't block the merge (GitLab's allow_failure). */
  optional?: boolean;
}

const SAID: Record<string, { mark: State; word: string; rank: number }> = {
  failure: { mark: "failing", word: "failed", rank: 0 },
  cancelled: { mark: "failing", word: "cancelled", rank: 0 },
  action_required: { mark: "asks", word: "needs action", rank: 1 },
  running: { mark: "working", word: "running", rank: 2 },
  queued: { mark: "idle", word: "queued", rank: 3 },
  manual: { mark: "idle", word: "manual", rank: 3 },
  neutral: { mark: "idle", word: "neutral", rank: 4 },
  skipped: { mark: "idle", word: "skipped", rank: 4 },
  success: { mark: "done", word: "passed", rank: 5 },
};
const said = (state: string) => SAID[state] ?? { mark: "idle" as const, word: state.replace(/_/g, " "), rank: 4 };

function CheckRow({ c }: { c: Check }) {
  const s = said(c.state);
  const name = c.url ? (
    <a class="m-id" href={c.url} target="_blank" rel="noopener">
      {c.name}
    </a>
  ) : (
    <span class="m-id">{c.name}</span>
  );
  return (
    <Row mark={s.mark} title={name} meta={[...(c.description ? [c.description] : []), ...(c.optional ? ["optional"] : []), s.word]} data-check={c.state} />
  );
}

export function CheckList({ checks, label = "Checks" }: { checks: readonly Check[]; label?: string }) {
  const [open, setOpen] = useState(false);
  const sorted = [...checks].sort((a, b) => said(a.state).rank - said(b.state).rank);
  const passed = sorted.filter((c) => c.state === "success");
  const rest = sorted.filter((c) => c.state !== "success");
  // All passed and few: each shows. Else they fold behind one row.
  const fold = passed.length > 0 && (rest.length > 0 || passed.length > 8);
  return (
    <div class="k-checks" role="list" aria-label={label} data-kit="checks">
      {rest.map((c) => (
        <div role="listitem" key={c.name}>
          <CheckRow c={c} />
        </div>
      ))}
      {fold ? (
        <div role="listitem">
          <Row mark="done" title={`${passed.length} passed`} open={open} keep onClick={() => setOpen(!open)} data-checks-passed>
            {passed.map((c) => (
              <CheckRow key={c.name} c={c} />
            ))}
          </Row>
        </div>
      ) : (
        passed.map((c) => (
          <div role="listitem" key={c.name}>
            <CheckRow c={c} />
          </div>
        ))
      )}
    </div>
  );
}
