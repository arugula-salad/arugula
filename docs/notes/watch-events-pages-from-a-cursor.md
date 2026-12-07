---
section: Fixed
title: watch events pages from a saved cursor
line: watch kind events takes after as a number or as text, so an agent can read the event log on from where it left off.
headline: no
---
`watch` kind `events` refused an `after` given as text ("invalid type: string, expected u64"), yet the tool's schema said `after` was text, since it's `digest`'s cursor too. A client that checks the schema couldn't read the log from a saved number. Now the schema says `after` is a number or text, and `events` takes either. When two kinds of a tool give one argument different types, as `show`'s `beside` does, the schema now says it can be either.
