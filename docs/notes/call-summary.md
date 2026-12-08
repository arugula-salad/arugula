---
section: Added
title: A call's summary, written on your machine
line: "With the call-transcriber Labs flag on, your machine writes a summary of a transcribed call when everyone leaves: what was decided, what's still open, and proposed issues and asks."
headline: no
---
The machine that transcribed the call's end summarises the whole call with
Claude Haiku: through Anthropic's API when `ANTHROPIC_API_KEY` is set in the
daemon's environment, or else Claude Code's `claude -p`. A call of fewer
than ten lines and under two minutes gets none. The summary posts to the
call's thread once control and the web draw it; its proposals are never
made by themselves.
