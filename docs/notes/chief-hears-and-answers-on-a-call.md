---
section: Fixed
title: Chief hears and answers you on a call
line: Chief, added to a call, now answers "Chief, …" and hold to ask. Before, it heard nothing addressed to it when your daemon runs as a service.
headline: no
---
Chief of staff on a call answered only to its full name, "Chief of staff", so "Chief, …" never reached it. And when the daemon runs as a macOS service, its talker couldn't find Claude Code's `claude` (in `~/.local/bin`, not on a service's `PATH`), so every turn meant for it, hold to ask included, failed in silence. The daemon now gives the talker the `claude` it finds for call summaries; the talker also looks where Claude Code's installer puts it, and logs when it finds none. Each call now has its own worker log, `calls/transcriber-<room>.log` in the state directory, so two calls at once don't overwrite each other's.
