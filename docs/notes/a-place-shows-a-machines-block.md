---
section: Added
title: A board or the Overview shows a machine's block
line: An agent can put a board, file, Changes, PR or embed block from its machine on a board or the Overview, and it looks the same there as on the machine.
needs: control
---
An agent's `show` with a place target now takes `pane: block` with the block's `%N`. The pane draws the block's own view over the place's live connection to its machine: the same board, the same file at its line, the same Changes or PR. Before, a place could show only a terminal or an agent's prompt from a machine, and these blocks were refused. A block whose machine is offline shows its last state. Editors, apps and the owner's own panels still aren't placed.
