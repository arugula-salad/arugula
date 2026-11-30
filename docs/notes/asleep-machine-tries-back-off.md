---
section: Changed
title: An asleep machine is tried less and less often
line: The web app tries a machine that's asleep or off the relay after 5 seconds, then 10, 20 and so on, up to about every ten minutes, and from the start once it's back or opened.
headline: no
---
A machine that Arugula cloud says is asleep, or whose daemon isn't connected to the relay, is dialed as soon as the cloud lists it as online. In case that word is missed, the page also tries it on its own: it used to do so about once a minute for as long as the page was open. Now it tries after 5 seconds, then waits twice as long each time, up to about ten minutes, so a machine that's been asleep for hours costs next to nothing. When the cloud says the machine is up, or you open it, it's dialed at once and the waits start short again.
