---
section: Changed
title: A board hears its row's last blocker close
line: A board's lead hears when a row's last blocker closes, on the same board too, and when one is closed by hand.
headline: no
---
`board.wait.changed` used to come only for a blocker held by another board, and only when its PR moved. Now a row whose last open blocker closes gets one with `what` `closed`, whether the blocker sits on the same board or another, and whether it was closed by hand or by a PR (`pr` names it then). Each close says it once. A board's lead's standing watch hears it, and the chief of staff's milestones board no longer depends on its gates being elsewhere.
