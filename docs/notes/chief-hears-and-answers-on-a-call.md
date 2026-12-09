---
section: Fixed
title: Chief hears and answers you on a call
line: Chief, added to a call, now answers "Chief, …" and hold to ask, and says so when it has no model to answer with, instead of staying silent. Hold to ask looks pressed and says "Listening…" while you hold it.
headline: no
---
Chief of staff on a call answered only to its full name, "Chief of staff", so "Chief, …" never reached it. A character's template now says the name people call it by on a call ("Chief" for the chief of staff), and its talker hears that too. And when the daemon runs as a macOS service, the talker couldn't find Claude Code's `claude` (in `~/.local/bin`, not on a service's `PATH`), so every turn meant for it, hold to ask included, failed in silence. The daemon now gives the talker the `claude` it finds for call summaries, and the talker also looks where Claude Code's installer puts it. When there's still no model to answer with, or it refuses (no login, no key), Chief says once on the call "I can't think right now, my model isn't set up on this machine." and logs why. Each call now has its own worker log, `calls/transcriber-<room>.log` in the state directory, so two calls at once don't overwrite each other's. While you hold "Hold to ask Chief" (mouse, touch or Space), it looks pressed and says "Listening…", so you can tell it's on.
