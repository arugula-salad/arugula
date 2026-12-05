---
section: Fixed
title: A board start on a Cloud workspace says it started
line: A lead that starts an issue's agent on a Cloud workspace gets its session and how to follow it, not a schema error; `to` a workspace starts it there too.
headline: no
---
`start_agent` with `board`, `issue` and `cloud_workspace` started the issue's
agent session but answered with an error, so the lead took it as a failure.
Its answer now has `agent_session`: the `ses_…`, the workspace, the row, and
how to follow it (the issue's thread, or `wait` with `agent_session`). A board
start whose `to` names a Cloud workspace now starts the session there, as
`cloud_workspace` does, instead of a block the box refuses.
