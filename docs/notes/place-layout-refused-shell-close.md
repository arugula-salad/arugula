---
section: Fixed
title: A refused shell close isn't sent again and again
line: When a terminal's shell ends and Arugula can't close its pane on a board or the Overview, the page says why once instead of retrying several times a second.
needs: control
headline: no
---
A board's or the Overview's terminal pane closes when its shell ends (#1863). If the change was refused, the page read the layout again and sent the same close at once, in a loop, for as long as the page was open. Now a refused close shows its reason once, the pane stays, and the close isn't tried again until the layout changes, waiting longer after each refusal. The shell coming back on its machine clears it.
