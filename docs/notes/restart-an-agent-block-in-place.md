---
section: Added
title: Restart an agent block on the same conversation
line: An agent block that's stuck or has stopped can be restarted in place from its ⋯ or the agent panel, on the same conversation, with its folder, worktree, mode and rules.
---
**Restart agent** in an agent block's ⋯ (and **Restart** beside Stop in the agent panel) stops its agent, whatever it's doing, and starts it again in the same block on the same Claude conversation. A block that's stalled mid-turn, or whose agent exited, comes back without losing its transcript, its board row or its issue. A working agent asks for one more click first, because the restart cuts its turn off. Messages queued while it was working are kept and sent once it's back. The transcript says who restarted it.

Agents can do it too: `agent_respond` with `action: restart` restarts an agent block the calling agent started.
