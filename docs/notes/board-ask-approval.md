---
section: Fixed
title: A board ask its issue's close clears is never a decision
line: When an issue closes before you answer its board ask, the note you get says nothing was chosen, and an approval is never approved by the close.
headline: no
---
- **Nothing reads as decided.** An ask cleared by its issue closing, its PR merging or its board closing used to say it "went with the recommended pick". Now it says nothing was chosen and the work went ahead assuming the recommendation, and you reply to decide. If the agent that closed it named what it went with, the note still says that was its pick.
- **Approvals.** An agent can mark a board ask as an approval (`board_write ask` with `approval: true`), for something only you may approve: a production write, a deploy, spending. If its issue closes first, nothing is approved and no pick is kept. The note says so, and the agent asks again.
- **No ask on finished work.** An ask on a row whose issue or PR is already closed, or whose board is closed, is refused with the reason, so its card no longer flashes in Needs you and vanishes.
- **The agent hears about it.** Closing an issue or a board answers with the open asks the close cleared. When a PR's merge clears one, the agent that asked is told, so it can ask again on a follow-up row.
