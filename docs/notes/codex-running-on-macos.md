---
section: Fixed
title: A running Codex session shows as running on macOS
line: A Codex session open in another terminal on a Mac now shows as running, and Continue here asks to move it here instead of opening it a second time.
headline: no
---
Until now only Linux could tell that a Codex session was open in a terminal, so on a Mac Continue here would start `codex resume` while the first `codex` was still writing the same session. Now macOS tells as well (from the files `codex` holds open), and a Codex session running at a terminal's prompt gets Move here as Claude Code's does: it's stopped there (as Ctrl-C would, then a polite terminate; never a kill) and continued in a pane. One open in the Codex app or an editor isn't stopped from here: quit it there.
