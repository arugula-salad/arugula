---
section: Added
title: "First run v2: the chief of staff starts by itself"
line: Behind First run v2's switch, off for everyone, a new account's chief of staff starts with no Start button, or says plainly how to get Claude Code ready.
headline: no
---
Only with First run v2's switch on (Arugula #2448). When the full-window chief of staff opens and nothing leads its room, it starts by itself, once, on this computer. The grants Start's card asks for today are given with no card. If Claude Code isn't installed or signed in there, one step says what to run (`curl -fsSL https://claude.ai/install.sh | bash`, then `claude` to sign in). It does the same for a missing Node 20+. It checks again every few seconds and starts as soon as Claude Code is ready, with nothing to press. A reload or a second window doesn't start a second one: start_agent's new `keep` answers with the chief of staff already running. `GET /api/agents/adapters` now says whether Claude Code is found and signed in. With the switch off, Start is today's. In the app, the sign-in now waits for the machine's join to land before the window goes on ("Finishing sign-in…", at most 10 s), so the window reaches its machine as one of its own windows from the start.
