---
section: Added
title: Boards say what's live, and where
line: A row whose merged work is running is marked Live in production, with the commit and when it was seen; board_read with live tells agents what each environment runs.
needs: control
---
What's live is worked out from what each environment actually runs: a project's newest applied deploy, or for Arugula's own server, what the running server says it is. A rollback takes the mark away. With no deploys there's no mark, and an agent is told what runs is unknown, never that something isn't live.
