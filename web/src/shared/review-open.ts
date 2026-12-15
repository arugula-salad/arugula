// Review a pull request in Arugula (Arugula #1789): the one way every place
// opens it, whether an Inbox item, a board's PR, its card or a PR pane. It
// opens as a forge block on one of the reader's machines, on its Files,
// beside its row's agent when a board knows one on the reader's machine,
// else alone (a coworker's PR has none), and goes there.

import type { PlatformApi } from "./platform-api";

/** Open `pr` (`owner/repo#N` or its link) to review it, and go to it. Throws why not. */
export async function openReview(api: Pick<PlatformApi, "openForge" | "goToPane">, pr: string, beside?: { machine: string; pane: number }): Promise<void> {
  if (!api.openForge) throw new Error("this page can't reach your machines");
  const at = await api.openForge(pr, { review: true, beside });
  api.goToPane(at.machine, String(at.pane), null);
}

/** Inbox kinds that open a PR to review it, not its page on GitHub. */
export const REVIEW_KINDS = new Set(["review_request", "changes_requested"]);
