---
section: Fixed
title: An agent that can't answer says so in the room
line: When the chief of staff, a board's lead or a mentioned agent can't answer a post (an API, login or credit error), its room gets one line saying why, with a link to its pane.
---
Before, an error such as "Credit balance is too low" showed only inside the agent's pane, and the room stayed silent. The line is posted once for a run of failed turns, so a retry loop doesn't fill the room. A Claude Code session in a terminal needs `arugula hooks install` again (or the plugin's update) for its new `StopFailure` hook.
