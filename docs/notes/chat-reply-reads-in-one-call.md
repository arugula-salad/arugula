---
section: Fixed
title: A reply a watch fires on reads in one call
line: An agent woken by a chat reply reads it with read_thread and the event's thread, or the reply's own seq, in one call.
headline: no
---
`chat.posted` and `chat.reply` events name a reply's `thread` (its first message's seq) and its `parent`, and `read_thread` with `thread` set to a reply's seq reads the thread that reply is in. An agent woken by either event no longer reads every thread in the room to find the reply. Needs the server release that carries it.
