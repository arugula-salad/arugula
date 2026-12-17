---
section: Changed
title: Locking a team cuts everyone else off at once
line: Locking a team closes what its other members have open on the team's machines right away, and while it's locked, sessions shared with one of them on a team machine wait too.
needs: control
---
A locked team's machines let only its owners in. Until now a teammate who had a terminal open on one of the team's machines kept it open after the lock. Now Arugula cloud closes it at once and gives them no new way in until the team is unlocked.

That includes a session an owner shared with one of them personally on a team machine: it's unreachable while the team is locked, and comes back when it's unlocked. Their own machines aren't touched.
