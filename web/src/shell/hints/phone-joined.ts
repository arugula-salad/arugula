// The phone, for someone signed in (Arugula #2165): the phone offer
// (./phone) is for a machine with no account, and once joined nothing else
// said the phone was there. Its fact: something on the owner's own machine
// waits on them, on a page that's joined to their account (the daemon's
// own page, joined, or control's page reaching it), and the page isn't a
// phone's already. Hooks on or off: a prompt in a terminal counts as much
// as a card. Once said, it holds for the page, so it stays on screen when
// the prompt's answered before it's read.

import type { Client } from "../client";
import type { Fact } from "./index";
import { factChanged } from "./facts";
import { controlState, subscribeControlState } from "../ui/control-state";
import { PHONE } from "../../shared/ui/phone";

let waited = false;
let watching = false;

/** It held on this page (so it's unseen, and said here): push-device's
 * toast keeps quiet until the next page, not one toast after another. */
export const phoneSaidHere = () => waited;

export function waitsWhileJoined(c: Client): Fact | null {
  if (!watching) {
    watching = true;
    subscribeControlState(factChanged);
  }
  if (!c.state || c.state.roles) return null;
  // control-state is the daemon's own page's word; control's page is signed
  // in by being there.
  if (!c.e2e && controlState()?.state !== "joined") return null;
  if (matchMedia(PHONE).matches) return null;
  waited ||= c.state.panes.some((p) => p.attention === "needs_input");
  return waited ? { args: {} } : null;
}
