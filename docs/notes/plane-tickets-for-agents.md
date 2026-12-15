---
section: Added
title: Agents read and start on Plane tickets
line: "An agent reading a Plane item (ALL-2212) gets its description and newest comments, a start card can name a Plane item, and Plane events name who changed it."
headline: no
---
- `forge_read` with `kind: issue` and `item: "ALL-2212"` now gives the item's description and its newest 20 comments, read from Plane as it is now, each with who wrote it. When Plane doesn't answer, the item still reads, with why its text is missing.
- `ask_approval` with `action: start` takes a Plane item (`ALL-2212`, or its `fi_` id): Approve starts an agent on the item as `start_agent` does, with no duplicate native issue.
- `plane.issue.updated` events carry `by_name`, the name Plane shows for who changed the item, beside `by`, its id.
- `tracker_write` says it writes any of a connected project's items, whoever filed them. By default a close still waits for a person.

Each reaches people with the server release that carries it.
