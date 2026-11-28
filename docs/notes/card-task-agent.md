---
section: Added
title: A chief of staff's card can start Codex, or a task
line: Your chief of staff can ask, on a card, for Codex or Claude on a short task with no issue (a second take on a Doc, some research), and an approved start can name Codex.
---
`ask_approval` `start` takes `agent` (`claude`, the default, or `codex`), and a new `task` action takes a prompt, `agent`, and an optional board or Doc it is for. Approve opens one agent block on that machine, in a worktree of its own (a copy of your chief of staff's repo, so your checkout isn't touched), in auto mode (Codex's own `agent` mode), and it posts its result where your chief of staff will see it. A machine without Codex set up says so on the card. No other agent can be put on a card.
