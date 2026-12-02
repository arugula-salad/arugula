---
section: Changed
title: The agent panel draws a transcript as the agent block does
line: An agent's transcript in the panel looks as it does in its block on Machines, Terminal shows only a real terminal, the chief of staff's tab reads Chat / Terminal, and its Restart is in the ⋯.
needs: control
---
- An agent's Transcript in the panel is its agent block's own log, the same one the block on Machines draws: its messages, thoughts and tool-call cards (folded to their line in the panel). An agent block's comes live as it works. Claude Code running in a terminal looks the same once its machine runs this release.
- Terminal shows the agent's own terminal UI, so it's there for Claude Code or Codex running in a terminal. An agent block runs its agent with no terminal, so its tab is just its transcript, with no Terminal toggle and no `v`.
- The chief of staff's tab shows its room, so its toggle reads Chat / Terminal, and Terminal is there only when it runs in a terminal.
- Restart for the chief of staff is in the ⋯ at the top of the panel now, not on a line of its own. It still asks before it restarts.
