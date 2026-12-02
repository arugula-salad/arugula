---
section: Fixed
title: A chief of staff outside a repo can get an agent started on an issue
line: Approving a start asked by a chief of staff in a folder that isn't a repo now starts the agent in a worktree of the project's clone on that machine, or says up front that there is none.
headline: no
---
A start approved from a chief of staff that works outside a git repo used to fail after you approved it. It now starts the agent in a new worktree of this machine's clone of the issue's project's repo, and the card names that repo. With no clone on the machine, the chief of staff is told so when it asks, and no card is raised.
