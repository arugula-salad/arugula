---
section: Fixed
title: Continue here says when Claude Code or Codex isn't installed
line: Continue here on a conversation whose program isn't on this machine now says so, with the command that installs it, instead of opening a tab that ends in "command not found".
---
Before it opens a tab, Continue here (and Move here) asks your shell, started as the tab's would be (a login shell, interactive, so ~/.zshrc counts), whether it finds `claude` or `codex`. When it doesn't, the conversation's row says "Codex isn't installed on this machine. Install it with "npm install -g @openai/codex", then continue here." (Claude Code's names its installer), and no tab opens; Move here leaves the conversation running where it is. When your shell is slow to start, it goes ahead as before.
