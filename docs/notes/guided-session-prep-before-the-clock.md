---
section: Added
title: Prep before a guided session's clock
line: A guided session's script can list prep in a Prep table. Your chief of staff does its share before the clock starts and tells the tester only what's left.
headline: no
---
A Doc section that holds a guided session's steps can also hold a table with a *Prep* column: what to set up before the clock starts, such as the test machine's user name, copying history in, or hooks and auto mode set the way the steps expect. Beside it, *Done when* says how to tell a row is done, and *Who* says whose it is. A row marked *tester* is left to the person running the steps. Any other row is the runner's. The runner (your chief of staff, or a board's lead) reads it with the `guided_session` tool's new `prep` kind, which starts nothing. It does each row it can with its own tools and checks *Done when*. It never restarts or updates the machine it runs on, and it leaves anything that needs a password, a sign-in or someone at the screen. Then it posts what's left in the call's room in one message, and starts the guided session (and its clock) when the tester says they're ready. A Prep table is never read as steps. Starting from the call bar's "Guide…" skips prep.
