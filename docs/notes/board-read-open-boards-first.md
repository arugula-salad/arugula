---
section: Changed
title: board_read lists a project's open boards and counts its closed ones
line: board_read with no board names the project's open boards and says how many are closed; closed: true lists the closed ones, the most recently closed first, and says when it shows only some of them.
headline: no
---
Before, the list named every board on one line, open and closed mixed, with no count, so a project with many closed boards hid the ones in use. Now an agent sees the open boards first, and `closed: true` lists the closed ones, 100 at most, under a line that says "Showing 100 of N" when there are more; `verbose: true` has them all.
