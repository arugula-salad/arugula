---
section: Added
title: A switch for the new first run, off for everyone
line: Nothing changes for you; the new first run, an account made in the app and then the chief of staff, is being built behind a switch that's off.
headline: no
---
The switch is a `first-run-v2` file in the machine's state dir. It's there for our rehearsals and tests, and nothing in the app offers it (docs/first-run-v2.md). It reaches a machine in two halves: the desktop app tells its pages the switch (an app cut), and the daemon's page draws the new first run (a daemon release). A rehearsal needs both.
