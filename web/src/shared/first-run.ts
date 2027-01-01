// First run v2 (Arugula #2448): the new first run, behind a switch that's off
// for everyone (docs/first-run-v2.md). The switch is the `first-run-v2` file
// in the machine's state dir (`arugula_proto::first_run`). The desktop app
// reads it and tells every page in its windows, the daemon's and the
// platform's alike, as `__arugulaApp.firstRunV2` (crates/desktop/src/cloud.rs,
// `init_script`). So it's on only in the app, on a machine that has the file,
// and off in a plain browser. A window hears it when it opens: it doesn't
// change under a page.

import { desktopApp } from "./desktop";

/** Whether First run v2's switch is on in this window: the one check the new
 * flow's pieces gate on. */
export function firstRunV2(): boolean {
  return desktopApp()?.firstRunV2 === true;
}
