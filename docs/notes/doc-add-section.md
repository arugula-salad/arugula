---
section: Added
title: An agent adds a section to a Doc
line: An agent adds a section, with its own heading, to a Doc it is writing: at the end, or before or after a section it names.
---
`doc` has a new kind, `add_section`. Given a Doc's block, a heading and
optionally an intent (one line on what the section will hold), it adds a
pending section, then `doc fill` writes it. `before` or `after` names an
existing section by its id or exact heading; with neither the section goes at
the end, and naming both, or a section the Doc doesn't have, is refused with
the sections it has. A Doc keeps the same limits as when it is made: 40
sections, a heading of at most 200 characters, an intent of at most 500.

A Doc kept on this machine takes all of it. A team's Doc takes a section at
the end for now; before and after are refused for it until the platform's write
takes a place.
