---
section: Fixed
title: Work from before sign-in is in your Default project
line: Sessions you started on a Mac before signing in now show in your Default project's Overview and Machines page, and open their panes.
---
On a machine that had just joined, control wouldn't tell it where your personal project was, because the machine had no grants yet. So the sessions made before sign-in stayed in no project: the Overview said "Running nothing · 3 elsewhere", and opening one showed "Nothing in Default". Now they move into your Default project when you sign in. If control can't answer at that moment, the daemon asks again a few seconds later, rather than waiting for its next reconnect.
