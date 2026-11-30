---
section: Fixed
title: Asleep machines aren't redialed every few seconds
line: The web app stops dialing a machine that's asleep or off the relay until Arugula cloud says it's back, and says so once in the console instead of on every try.
headline: no
---
A machine that Arugula cloud says is asleep, or whose daemon isn't connected to the relay, used to be dialed again every five seconds or so for as long as the page was open, with a console line each time. Now the page waits until the cloud lists the machine as online, then dials it once. If that word is missed, it tries again after a few seconds, then less and less often, down to about once every ten minutes. Opening the machine still dials or wakes it as before, and a link that drops for any other reason is retried as quickly as it was.
