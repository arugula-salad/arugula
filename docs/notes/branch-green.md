---
section: Added
title: Main going green again is an event
line: When main's checks pass again after a red, a `github.branch.green` event says so once, and the chief of staff tells you instead of polling for it.
headline: no
---
`github.branch.green` comes once when a branch's checks pass on its head after a check failed there, not on every green commit after it. It names the `branch`, the green commit (`sha`), the commit it went red on (`from`) and the classes of the failures it recovered from (`classes`), and a watch can match on each, such as `{"branch": "main"}` or `{"branch": "main", "classes": "test"}`. The chief of staff watches it on `main` beside its red doorbell. It fires once the cloud's server release is out.
