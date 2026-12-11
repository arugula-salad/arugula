---
section: Fixed
title: A call cut off by a restart still gets its summary
line: "If your machine restarts or updates mid-call, or its transcriber stops, it writes the call's summary once the call is over, from the transcript already posted, and only once."
headline: no
---
The machine asks control a minute after it starts, and whenever its
transcriber leaves without a summary, for the calls it transcribed last
that ended with none. While such a call is still on, it asks again every
two minutes for up to three hours. Control gives each call's summary once.

`arugula calls summarise ROOM [--to SEQ]` writes one by hand on the machine
that transcribed the call, from the room's transcript posts since its last
summary, up to post SEQ. It needs control's side, in the next server
release.
