---
section: Added
title: First run v2: the first conversation fills the window
line: Behind First run v2's switch, which is off for everyone, the first chief of staff conversation fills the desktop app's window and moves into the Overview's panel once it's ready.
headline: no
---
Only on a machine with First run v2's switch on (the `first-run-v2` file in
its state dir, Arugula #2448), in a desktop app that passes the switch to
its pages. The conversation moves into the panel, with the full app around
it, when the chief of staff's post says the full app is ready (its
`first_run_ready` signal) or the person presses Open the full app, and it
stays there from then on. With the
switch off, nothing changes.
