---
section: Changed
title: A CLI's sign-in is a viewer elsewhere after 12 hours
line: "`arugula login` has full use of the machine it runs on. Other machines get full use for 12 hours after you click Allow, then viewer access until you run `arugula login` again."
needs: control
---
A CLI's sign-in is a file that anything running as you on that computer can read. `arugula login` now tells Arugula cloud which machine it runs on. Machine tokens give it your full role on that machine. On your other machines, and your team's, they give your full role for 12 hours after the browser's Allow, then viewer access at most. When a token comes back as a viewer's, the CLI says so. Running `arugula login` again, while still signed in, signs in afresh and ends the old session. A CLI signed in before this update starts with viewer access on your other machines: run `arugula login` once on it to get full use back.
