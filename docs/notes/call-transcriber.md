---
section: Added
title: Your machine can transcribe your calls
line: "With the call-transcriber Labs flag on, a voice call you join is transcribed on your machine with local Whisper, by speaker, and posted to its thread."
headline: no
---
Turn it on with `arugulad flags call-transcriber on` (it needs `uv`). When
you join a call nobody transcribes, control asks your machine: it hears
each person's track on its own, transcribes it locally (no audio is kept),
and posts the transcript to the call's thread about every 30 seconds.
Anyone on the call can pause it. The first call downloads Whisper
`small.en` and the worker's Python packages.
