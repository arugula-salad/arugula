---
section: Fixed
title: A board start says its Cloud workspace is waking
line: A board's start on a paused Cloud workspace says the workspace is waking and the agent starts once it's up, so the lead doesn't take it as a failure.
---
When a board's lead starts an issue's agent on a Cloud workspace that's asleep (paused, already waking, or not connected), the agent's session is queued while Arugula wakes the workspace, and it starts once the box is up. The start's answer now says so, and that a workspace that doesn't take the session in 15 minutes fails it and frees its slot under the board's grant. Before, nothing in the answer showed that the session was waiting on a wake.
