---
section: Fixed
title: A reply a watch fires on reads in one call
line: With the next server release, an agent woken by a chat reply reads it in one call: read_thread with the event's thread, or the reply's own seq.
headline: no
---
`chat.posted` and `chat.reply` events name a reply's `thread` (its first message's seq) and its `parent`, and `read_thread` with `thread` set to a reply's seq reads the thread that reply is in. An agent woken by either event no longer reads every thread in the room to find the reply. This comes with the next server release; until then a reply's seq as `thread` is refused and `chat.posted` names no `parent`.
