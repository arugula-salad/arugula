// This Mac's screen, recorded by the desktop app for a guided session
// (Arugula #2261, crates/desktop/src/screen.rs). The daemon can't record
// it: macOS gives Screen Recording only to an app the person allows, and
// the daemon has no bundle. So in the app on a Mac, Record… offers
// "Record this Mac's screen":
//
// - the app starts `screencapture -v` into Movies/Arugula, its file named
//   with the moment it started, the first thing the daemon's guided_clips
//   reads a recording's start from;
// - then it's marked on the guided session as #2244's ⌘⇧5 recording is
//   (`recordGuided`, with this Mac), and this Mac's daemon cuts the clips
//   once the session ends. If marking fails, the app stops and drops its
//   few seconds of recording. Two windows on the same call start one
//   recording: the second joins the first (`already`);
// - the page stops it when the session ends or the call it started on is
//   hung up (`screenDone`). The app stops it too when this page goes and
//   when it quits.

import { macScreenAccess, startScreenRecording, stopScreenRecording } from "../desktop";
import type { GuidedRecorder } from "../proto";
import { currentCall, subscribeCall } from "./call";
import { guidedOf, recordGuided, subscribeGuided, watchGuided } from "./guided";
import { screenDone, screenFailedWords } from "./guided-words.ts";

/** This Mac among `machines` (the person's machines that can cut clips),
 * when the page is in the desktop app on it and the app can record. */
export async function thisMac(machines: readonly GuidedRecorder[]): Promise<GuidedRecorder | null> {
  if (!machines.length) return null;
  const here = (await macScreenAccess())?.machine;
  return machines.find((m) => m.id === here) ?? null;
}

/** Why the app's recording didn't start: `denied` when it's macOS's
 * Screen Recording (the pane offers its settings). */
export class ScreenFailed extends Error {
  constructor(readonly denied: boolean, words: string) {
    super(words);
  }
}

/** Record this Mac's screen for guided session `id` on `room`'s call, and
 * mark it there as recorded on `machine` (this Mac). Rejects with a
 * `ScreenFailed` when the app couldn't start, and with control's words
 * when marking failed. */
export async function recordThisMac(room: string, id: string, machine: string): Promise<void> {
  let already = false;
  try {
    already = (await startScreenRecording(id)).already;
  } catch (e) {
    // The app's refusals arrive as its words, not an Error.
    const why = e instanceof Error ? e.message : String(e);
    throw new ScreenFailed(why === "denied", screenFailedWords(why));
  }
  try {
    await recordGuided(room, id, machine);
  } catch (e) {
    // Another window's recording is that page's to stop.
    if (!already) await stopScreenRecording(id, true);
    throw e;
  }
  follow(room, id);
}

/** The recordings this page stops, by guided session. */
const following = new Map<string, () => void>();

/** Stop guided session `id`'s recording once it's done (`screenDone`). */
function follow(room: string, id: string) {
  if (following.has(id)) return;
  const onCall = currentCall()?.room === room;
  const unwatch = watchGuided(room);
  const offs: (() => void)[] = [];
  let over = false;
  const done = () => {
    if (over) return;
    over = true;
    for (const off of offs) off();
    unwatch();
    following.delete(id);
    void stopScreenRecording(id);
  };
  const check = () => {
    if (screenDone(guidedOf(room).session, id, currentCall(), room, onCall)) done();
  };
  offs.push(subscribeGuided(check), subscribeCall(check));
  following.set(id, done);
  check();
}
