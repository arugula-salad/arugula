---
section: Removed
title: Machines take Arugula cloud's sign-in only
line: A machine lets people and other machines in through Arugula cloud with their sign-in alone, no longer with a device key, and a machine joined before keeps working.
headline: no
---
Since machine tokens (v0.70.98), the web page, the apps and the CLI reach a machine with Arugula cloud's sign-in, and other machines do too. Now that's the only way in through Arugula cloud, besides read-only links. A device key alone (a browser's, a CLI's from `arugula login --device`, another machine's, or a block's grant one signed) is turned away.

A machine that joined with a code before is now joined on Arugula cloud's word, as one joined with `arugulad join --token` is. It keeps its account, its team and the teams sessions on it are shared with, and nobody has to join it again. A Cloud workspace takes its project's delegation on Arugula cloud's word too, so it isn't rebuilt and its standing grant for runs isn't renewed. A standing grant or a revoke that an owner's device signed, from before passkeys signed them, no longer counts.

**After updating, don't downgrade `arugulad` below this release.** An older one can't read the `control.json` this one writes back, and runs as not joined. If you must go back, run `arugulad leave`, then join again.
