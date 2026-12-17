// The review you just sent, shown on the PR block before the forge's read
// has it (Arugula #2369). A linked repo's block reads Arugula cloud's
// mirror, which hears of the review from GitHub's webhook a moment later,
// so the read right after Send can still lack it. Until a read has a newer
// review of yours, the block draws yours: your avatar with its mark, and no
// "Your review is asked for". It's drawn only once the daemon said the
// forge took it, the block reads again a few seconds on, and it's let go
// after HOLD_MS even unconfirmed: then the block shows what the forge says.

import type { ForgeState, ReviewEvent, ReviewState } from "../../shared/proto.gen";

/** A review this page sent: its state, and how many of yours the block had then. */
export interface MyReview {
  state: ReviewState;
  had: number;
  at: number;
}

/** When the block reads again after a review is sent. */
export const RE_READ_MS = 5_000;
/** How long a review no read has shown is still drawn. */
export const HOLD_MS = 120_000;

const STATE: Record<ReviewEvent, ReviewState> = { approve: "approved", request_changes: "changes_requested", comment: "commented" };

const mine = (s: ForgeState) => {
  const me = s.me?.toLowerCase();
  return me ? (s.pr?.reviews ?? []).filter((r) => r.author?.toLowerCase() === me).length : 0;
};

/** What to hold once `event` is sent on `s`; none when the block doesn't know who you are. */
export function sentReview(s: ForgeState | null, event: ReviewEvent, now = Date.now()): MyReview | null {
  return s?.me && s.pr ? { state: STATE[event], had: mine(s), at: now } : null;
}

/** Whether a read has it: more reviews of yours than when it was sent. */
export function confirmed(s: ForgeState | null, m: MyReview): boolean {
  return !!s && mine(s) > m.had;
}

/** The state with your review in it, until a read confirms it or HOLD_MS passes. */
export function withMyReview(s: ForgeState | null, m: MyReview | null, now = Date.now()): ForgeState | null {
  if (!s?.pr || !s.me || !m || confirmed(s, m) || now - m.at >= HOLD_MS) return s;
  const review = { id: `sent-${m.at}`, author: s.me, state: m.state, commit: s.pr.item.head.sha, stale: false, at: m.at, body: null, url: null };
  return {
    ...s,
    pr: { ...s.pr, reviews: [...s.pr.reviews, review] },
    // Answered: it isn't asked of you any more.
    wants: s.wants.filter((w) => w.kind !== "review"),
  };
}
