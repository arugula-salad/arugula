// Why GitHub won't merge an open PR yet, and whether your approval counts
// (Arugula #1789), in the PR block's next-step strip: from the daemon's
// `ForgeState.gate`, GitHub's review decision, merge state and the base
// branch's rules.

import type { MergeGate, YourApproval } from "../../shared/proto.gen";

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** What the reviews still need: "Needs 1 more approval, one from
 * @org/team". Null when no review stands in the way. */
export function needsWords(g: MergeGate): string | null {
  if (g.decision === "changes_requested") return "Changes were requested: it merges once they're approved";
  if (g.decision !== "review_required") return null;
  const owners = g.code_owners && g.owners?.length ? g.owners.map((o) => `@${o}`).join(", ") : null;
  if (g.needed == null) return owners ? `Needs an approval from ${owners}` : "Needs an approving review";
  const left = Math.max(g.needed - g.approvals, 1);
  const count = g.approvals > 0 ? plural(left, "more approval") : plural(left, "approval");
  return owners ? `Needs ${count}, one from ${owners}` : `Needs ${count}`;
}

/** Whether the reader's approval would count, said after what's needed. */
export function yoursWords(y: YourApproval): string | null {
  switch (y) {
    case "counts":
      return "yours counts";
    case "not_owner":
      return "yours counts toward the number, not as a code owner's";
    case "given":
      return "you approved it";
    case "author":
      return "you opened it, so yours doesn't count";
    case "cant_write":
      return "yours doesn't count: you can't write to the repository";
    default:
      return null;
  }
}

/** The strip's line for an open PR that won't merge yet, or null: what
 * the reviews need and whether yours counts, else the merge state's
 * reason. `base` is the branch it merges into. */
export function gateWords(g: MergeGate, base: string): string | null {
  const needs = needsWords(g);
  if (needs) {
    const yours = g.decision === "review_required" ? yoursWords(g.yours) : null;
    return yours ? `${needs}; ${yours}` : needs;
  }
  if (g.state === "behind") return `Behind ${base}: update its branch to merge`;
  if (g.state === "blocked") return "GitHub's rules still block it (required checks, or another rule than reviews)";
  return null;
}
