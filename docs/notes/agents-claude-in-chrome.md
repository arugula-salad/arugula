---
section: Added
title: Agents can start with Claude in Chrome
line: An agent your agent starts can now use Claude in Chrome in your own Chrome (start_agent chrome, or arugula agent --chrome), and the start says when it has no browser.
headline: no
---
An agent started through Arugula never got Claude in Chrome, even with it on by
default in your own Claude Code: Claude Code started that way only turns it on
when asked. `start_agent` takes `chrome: true` now, for a board's agents too, and
`arugula agent --chrome` does the same. The tools work in the Chrome of the
machine the agent runs on, once the extension is connected there. Each start's
answer says whether the agent has a browser.
