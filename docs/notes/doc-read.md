---
section: Added
title: An agent reads a Doc without opening it
line: An agent reads a Doc's markdown with doc read, which opens no block beside its pane.
---
`doc` has a new kind, `read`. Given a Doc's id, it answers with the Doc's
title and each section's heading and markdown (or, for a section not yet
written, what it is meant to hold), and opens no block. A team's Doc (`pdc_…`)
is read from Arugula cloud in the current project, or in `project` when it's
another; a Doc kept on this machine is read from its library. As with
`doc open`, only the owner's own agents may read one, and a long Doc stops at
64 KB of markdown, saying where.

Before, an agent could only read a Doc with `doc open`, which opens it in a
block to fill. A call's talker needs a plain read for its questions, and an
agent answering from a Doc doesn't need a block.
