---
section: Added
title: A card can start an ACP agent set up in Settings
line: An approval card can start an ACP agent you set up in Settings, by name. A card never carries a command line.
headline: no
---
Settings › Machine › Agents has a new "ACP agents" part: a name (lowercase letters, digits and `-`, up to 32, never `claude` or `codex`) and the command it runs, which the daemon keeps in `acp-agents.json` in its state directory, for its owner alone. The Start an agent dialog's "Another ACP agent…" offers them by name too. `ask_approval`'s `agent` may now be one of those names, for a `start` or a `task`: a name this machine hasn't set up is refused, listing the ones it has, and a command line is refused outright. When you approve, the daemon looks the name up again and runs the command it has then, in mode `auto`; if you removed the agent since, the card fails saying so.
