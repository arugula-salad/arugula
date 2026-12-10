---
section: Fixed
title: An approval asked on a board is never approved by a close
line: An agent's board ask can be marked as an approval, and closing its issue unanswered approves nothing. Closing an issue now tells the agent which open asks it cleared.
headline: no
---
`board_write ask` takes `approval: true` for a question only you may answer, such as a production write, a deploy or spending. If its issue closes before you answer, the ask is withdrawn unanswered, no pick is kept for it, and the note you get says nothing was approved. `issue_write close` answers with the open asks the close cleared, so the agent can ask again on a follow-up row.
