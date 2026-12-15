---
section: Added
title: Board rows say when Plane disagrees
line: A board row for a Plane item says when Plane and the work disagree, in a muted chip beside its note, with Plane's state on hover.
needs: control
---
A row whose primary item is a Plane item gets a muted chip beside its note (never in its place), on the board's tile and in its drawer, and on the row's marks line in `board_read`'s text:

- **Plane says In Progress · nothing attached**: Plane has the item in a started state, so the row stays in Doing, but no PR, agent block, run or session is on it.
- **merged; Plane still open**: a PR attached to the row merged, so the row is in Review, while Plane still has the item open.

Hover the chip for Plane's state and what's attached, such as `Plane: In Review (started). Attached: acme/app#12, merged.`
