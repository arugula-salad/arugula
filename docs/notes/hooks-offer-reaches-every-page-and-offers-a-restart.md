---
section: Fixed
title: The hooks offer shows in the app; Claude restarts
line: Claude Code at a permission prompt without Arugula's hooks offers them in the desktop app and on app.arugula.io too, and once they're in, a Claude started before them offers a one-click restart on the same conversation.
---
When Claude Code stopped at a permission prompt in a terminal without Arugula's hooks, the pane's "Answer these from anywhere · Turn on" chip only appeared on the machine's own local page. In the desktop app once it's signed in, and on app.arugula.io, which reach the machine through Arugula cloud, it never appeared, so a first run never saw it. It now appears there too. It also replaces a tip already showing in that pane (such as the one about a command's mark), instead of waiting behind it.

Claude Code reads its hooks only when it starts. After Turn on, or after `arugula hooks install` (or `arugula setup`) run in a pane or in another terminal, a pane whose Claude Code started before the hooks now says "Hooks apply from Claude's next start", with a Restart Claude button. The button stops that Claude Code gently and starts it again in the same pane with `claude --resume` on the same conversation (new: `POST /api/panes/N/restart-agent`). Nothing restarts unless you click.
