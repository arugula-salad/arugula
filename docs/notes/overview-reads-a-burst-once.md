---
section: Fixed
title: The Overview keeps up with CI without slowing boards
line: When a CI run updates many boards at once, the Overview reads them together instead of one at a time, so boards stay quick for everyone while checks run.
headline: no
---
A CI run's webhooks change the boards of its PRs a few at a time. The Overview used to read each board again on every change, in every open tab. Now it reads the first board at once and the rest of a burst together, in its one read of all the boards when they're a third of them or more.
