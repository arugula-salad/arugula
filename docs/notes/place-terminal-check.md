---
section: Fixed
title: A placed terminal must be a shell
line: show kind place refuses a terminal, run or prompt ref that isn't one, and a terminal with no ref opens a new shell.
headline: no
---
`show` kind `place` now checks a `terminal`, `run` or `prompt` ref on this machine against the pane it names. A Changes block, a PR block or an agent block placed as a terminal is refused, saying what it is and what to show it as; a pane that isn't there is refused too. A `terminal` with no `ref` opens a new shell for your person, in a session of their own named for the place and not the agent's tab, and places it: the agent types into it with `send_input`, and they press Enter.
