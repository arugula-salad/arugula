---
section: Changed
title: A bare "Arugula #N" in a PR body only links
line: A merged PR closes an issue by "Closes Arugula #N" or by naming it in its title, merge queue or not; a bare "Arugula #N" in its body only links, and the row says why it's still open.
---
- `(Closes Arugula #N)` in a PR's title now closes the issue. Before, words inside the title's parentheses made it only link, so queued PRs titled that way left their issues open.
- A bare `Arugula #N` in a PR's description links the issue without closing it. Write `Closes Arugula #N` to close.
- A board row that a merge left open says why ("part of: more PRs to come", "only mentioned by owner/repo#N") until someone gives a reason of their own.
