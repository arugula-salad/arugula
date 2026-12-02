---
section: Fixed
title: A board start can take a held row
line: start_agent with a board takes take: true, so a held row's refusal now names something that works.
headline: no
---
A board start refused for a row another session holds said to pass `take: true`, but a board start didn't take it. It does now, and the new agent holds the row, as a plain start does. This machine also tells Arugula cloud when a named session's pane closes, so cloud can let go of that session's holds once it takes the word.
