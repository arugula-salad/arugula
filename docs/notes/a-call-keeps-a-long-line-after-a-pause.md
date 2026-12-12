---
section: Fixed
title: A call keeps a long line said after a pause
line: On a call, a long stretch of what you said could go missing from the transcript when you'd paused before it. It's kept now, and so is a long line you say quietly, marked as an aside.
---
Whisper's guess that there was no speech is taken at the start of its window, so a long line after a quiet stretch could get a high one, and that alone dropped it. A line of six words or more is now dropped only when Whisper is unsure of it or it loops. A turn well under your usual level is still dropped as someone else in the room, unless it runs to 40 words or more: then it's kept and marked an aside.
