---
section: Fixed
title: The panel's Transcript reads Claude Code's conversation
line: Claude Code in a terminal shows its whole conversation in the agent panel's Transcript, scrolls freely and follows new turns at the bottom.
---
The agent panel's Transcript for Claude Code running in a terminal pane (a board's lead, the chief of staff) used to be the terminal's screen, folded: it showed only what was on screen, and scrolling up in the Terminal view changed what it showed. It now reads the conversation itself, from the transcript file Claude Code writes, through the machine's new `GET /api/panes/N/conversation`. You see the whole conversation, newest at the bottom, with tool calls folded to one line as an agent block's are. New turns appear as they're written; if you've scrolled up, the panel stays where you are. When no conversation is found (no hooks and no session file, or a machine whose Arugula is older), the panel says so and offers the Terminal view instead.
