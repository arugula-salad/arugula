---
section: Changed
title: A machine that doesn't answer is tried less often
line: The web app tries a machine it can't reach again after a quarter of a second, then twice as long each time, up to about every five minutes, and at once when you're back.
headline: no
---
When the page couldn't reach a machine (a timeout, a network error, a daemon that wouldn't finish connecting), it tried again every five seconds or so for as long as the page was open, and a hidden tab started those tries over about once a minute. Now the first few tries still come quickly, so a daemon restarting is back at once, and after that each wait is twice as long as the last, up to about five minutes. Going back online, showing the page again, or Arugula cloud saying the machine is up tries it at once and starts the waits short again. A hidden tab no longer does.
