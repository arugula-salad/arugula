---
section: Fixed
title: A chief of staff joins a call in seconds, not a minute
line: Your chief of staff joins a call in about 7 seconds, where it could take a minute after a cache clear: the call worker is built and its voice models loaded when Arugula starts, in a cache of its own.
headline: no
---
The call worker's Python packages used to live in `uv`'s shared cache, so `uv cache prune` or clearing `~/.cache` meant the next call rebuilt them while you waited. They now live in Arugula's state folder (`calls/uv`, about 3.5 GB), and Arugula builds them and loads Whisper, the turn model and Kokoro each time it starts or updates. `calls/warm.log` says how long that took.
