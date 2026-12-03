---
section: Added
title: A board runs issue agents on Cloud workspaces
line: A board's lead can start an issue's agent on one of the project's Cloud workspaces, under the board's grant, waking it if it's paused.
---
A board's lead passes `cloud_workspace` with `board` and `issue` to `start_agent`, and the issue's agent runs on that Cloud workspace instead of one of your machines, so a board can work more issues at once than your own machines can take. It's the issue's agent session there: it works in the issue's thread, where the lead's posts are its prompts, it counts against the board's grant like any of its agents, and its pull request is sent from its card. A workspace whose Arugula didn't connect when it last woke is woken once more first, with its disk as it was.
