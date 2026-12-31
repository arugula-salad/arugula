---
section: Fixed
title: The desktop app shows this machine when our servers are down
line: Signed in, the desktop app no longer opens to a blank window when it can't reach Arugula's servers: it shows this machine's own page, says so, and goes back once they answer.
---
While Arugula's servers didn't answer (a refused or timed-out connection, or
an error from them), a signed-in desktop app opened on their page anyway and
showed a blank window, and quitting and reopening it didn't help until they
came back.

Now the app checks the servers itself. While they don't answer, its windows
show this machine's own page, where its panes and agents work as usual,
with a notice at the foot: "Can't reach Arugula's servers." New windows open
there too. Once the servers answer, those windows go back to the app's usual
page on their own. A window you sent to *This machine* yourself stays there.

It needs this release's desktop app.
