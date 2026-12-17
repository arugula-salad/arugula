// Review a pull request in Arugula (Arugula #1789): the one way every place
// opens it, whether an Inbox item, a board's PR, its card or a PR pane. It
// opens as a forge block on one of the reader's machines, on its Files,
// beside its row's agent when a board knows one on the reader's machine,
// else alone (a coworker's PR has none). On a place (the Overview, a
// board's page) it opens there, as a pane of that place (Arugula #2368);
// elsewhere it goes to it on its machine.

import { createContext } from "preact";
import type { LayoutNewPane } from "./proto";
import type { PlatformApi } from "./platform-api";

/** Shows a pane on the place the reader is on, beside the one they're in. */
export type ShowHere = (pane: LayoutNewPane) => Promise<void>;

/** The place the reader is on, its `ShowHere`: the Overview's or a board's page. Null off a place. */
export const ReviewHere = createContext<ShowHere | null>(null);

/** A review block's title on a place: `Review owner/repo#N`. */
export function reviewTitle(pr: string): string {
  const m = pr.match(/github\.com\/([^/]+\/[^/]+)\/pull\/(\d+)/);
  return `Review ${m ? `${m[1]}#${m[2]}` : pr}`;
}

/** Open `pr` (`owner/repo#N` or its link) to review it, and go to it: in `here`'s place when given. Throws why not. */
export async function openReview(api: Pick<PlatformApi, "openForge" | "goToPane">, pr: string, beside?: { machine: string; pane: number }, here?: ShowHere | null): Promise<void> {
  if (!api.openForge) throw new Error("this page can't reach your machines");
  const at = await api.openForge(pr, { review: true, beside });
  if (here) return here({ kind: "block", ref: `%${at.pane}`, title: reviewTitle(pr), machine: at.machine, state: null });
  api.goToPane(at.machine, String(at.pane), null);
}

/** Inbox kinds that open a PR to review it, not its page on GitHub. */
export const REVIEW_KINDS = new Set(["review_request", "changes_requested"]);
