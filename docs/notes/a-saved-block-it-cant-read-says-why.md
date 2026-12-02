---
section: Fixed
title: A saved board or file it can't read says why
line: After a restart, a board or file block whose saved layout entry this build can't read stays in its place with an error saying why, instead of disappearing.
headline: no
---
Board and file blocks are the first typed blocks (Arugula #1798): their
settings and what the page draws are checked against one set of types on the
daemon and in the web client. A saved one that's malformed, or saved by a
newer Arugula, is kept as it was, so a build that can read it brings it back.
