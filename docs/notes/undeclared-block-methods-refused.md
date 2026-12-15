---
section: Changed
title: A block method its type doesn't declare is refused
line: Calling a block method its type doesn't declare, by `arugula call` or the API, is now refused for everyone, the owner too.
headline: no
---
Every block type lists the methods it answers and who may call each. Until now, a method missing from that list still reached the block under the old rules, and the daemon logged it. A week of those logs found no such call, so a method a block type doesn't declare is now refused before it reaches the block, with the same words as a method the block doesn't have (`forge blocks have no method "x"`).

Nothing you do in the app changes. The usage reports no longer carry would-be refusals.
