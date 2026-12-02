---
section: Fixed
title: Watch a board's waits by project
line: A watch on board.wait.changed can be made for a project's boards or for one board.
headline: no
---
A `board.wait.changed` watch refused a project in its match, saying the type matches on board, item, blocker, pr and what. It now matches on project too, as `board.closed` and `board.lead.lost` do, and a watch with no project gets the current project's.
