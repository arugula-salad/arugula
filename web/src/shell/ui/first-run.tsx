// First run v2 (Arugula #2448) on the daemon's own page: while the switch is
// on (`firstRunV2`, shared/first-run.ts), the first-start home (where today's
// run shows Your work, `firstStartHome`) is this screen, in the whole window:
// no rail, no sidebar, nowhere else to go. It's the first screen before
// there's an account, so only the daemon's page (`frame` "own") draws it, not
// a machine's page in the app's frame. While the switch is off, nothing here
// is drawn and today's run is as it was.
//
// This is the new flow's home, empty for now: the account made in the app
// (#2449) lands here; after it, the platform page's full-window chief of
// staff (#2451) gates on the same `firstRunV2()`.

import { EmptyState } from "../../shared/ui/block-states";
import { firstRunV2 } from "../../shared/first-run";
import type { Client } from "../client";
import type { Frame } from "./app";
import { firstStartHome } from "./conversations";

/** Whether this page shows the new first run now: the switch is on, this is
 * the daemon's own page, and the machine is at its first-start home. */
export function firstRunV2Home(client: Client, frame: Frame): boolean {
  return firstRunV2() && frame === "own" && firstStartHome(client);
}

/** The new first run's screen. A placeholder until #2449 fills it. */
export function FirstRunV2() {
  return (
    // `.empty`: the whole window, centred, with nothing around it.
    <main class="empty" data-first-run-v2>
      <EmptyState where="page" title="The new first run goes here." />
    </main>
  );
}
