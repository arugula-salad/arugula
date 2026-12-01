---
section: Fixed
title: A terminal re-wraps its lines when a phone turns
line: A pane opened on a phone, then turned or opened wider, wraps its long lines at the new width, with no prompt left in the middle of earlier output.
headline: no
---
A pane's long lines came to a newly opened window as separate lines, so when the pane then got wider (a phone turned on its side, or a pane first opened narrow), they stayed broken at the old width while the shell drew its prompt for the new one, and that prompt landed in the middle of earlier output. A newly opened pane now gets its long lines as wrapped lines, so they re-wrap at any width.
