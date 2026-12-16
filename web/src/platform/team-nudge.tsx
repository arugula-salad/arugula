// The word about teams at the moment a person reaches for someone else
// (Arugula #2335), as hints are (aru-127): from a fact, never a timer or
// first sign-in. The fact is Share on a Doc of their own while they're in
// no team: there's nowhere to share it, so Share says what a team is and
// offers New team…. Answered either way (New team… or Not now), it's seen
// for good, per account (shared/seen, `/api/me/prefs`), so web and the
// desktop app say it once between them; with Tips off it never shows.

import { Button } from "../shared/kit/button";
import { markSeen, seen, seenReady, tipsOn } from "../shared/seen";
import { Modal } from "../shared/ui/modal";
import { openNewTeam, TEAM_GIVES } from "./new-team";
import { session } from "./session";

/** What "seen" remembers (`seen:teams.nudge`). */
export const TEAM_NUDGE = "teams.nudge";

/** Whether to say it: in no team, Tips on, and not yet answered. Read
 * with `subscribeSeen` and the session's subscription, for when they load. */
export const nudgeTeam = () => seenReady() && tipsOn() && !seen(TEAM_NUDGE) && !session.projects.some((p) => p.team);

/** The word itself, for a Doc: `close` once it's answered. */
export function TeamNudge({ close }: { close: () => void }) {
  const answer = (make: boolean) => {
    markSeen(TEAM_NUDGE);
    close();
    if (make) openNewTeam();
  };
  return (
    <Modal
      close={() => answer(false)}
      title="Share with a team"
      root={{ "data-team-nudge": true }}
      buttons={
        <>
          <Button onClick={() => answer(false)} data-team-nudge-later>
            Not now
          </Button>
          <Button kind="primary" onClick={() => answer(true)} data-team-nudge-new>
            New team…
          </Button>
        </>
      }
    >
      <p>Docs are shared by moving them into a team, where everyone in it can read them.</p>
      <p class="dim">{TEAM_GIVES} One person is fine to start.</p>
    </Modal>
  );
}
