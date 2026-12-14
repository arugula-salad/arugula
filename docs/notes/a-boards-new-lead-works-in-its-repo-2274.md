---
section: Fixed
title: A board's new lead works in the board's own repo
line: A "Lead this board" card starts a new lead in the repo the board's rows are in, or the one the card names, and never in another of the project's repos.
headline: no
---
A "Lead this board" card for a new lead, asked by a chief of staff that works in no repo, could start the lead in a worktree of whichever of the project's repos came first. That happened when the board's rows weren't in a repo yet. The lead now works in the board's repo: the one the card names (`ask_approval` `run_board` takes `repo`), else the one the board's rows' issues and PRs are in, else the project's only linked repo. The card names it on its **Lead** line. When the board has no rows in a repo yet and the project links several, the card isn't raised, and the refusal says to name one. A lead machine with no clone of the board's repo starts nothing, and the card says so before Approve.
