---
section: Fixed
title: Watch a board's lost lead by project
line: A watch on board.lead.lost can be made for a project's boards or for one board.
headline: no
---
A `board.lead.lost` watch could not be created: with no match it asked for a project, and with a project or a board it said the type matches on board and machine only. It now matches on board, project and machine, as `board.closed` does, and a watch with no project gets the current project's.
