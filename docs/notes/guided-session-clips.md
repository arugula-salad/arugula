---
section: Added
title: A clip and a still for each snag in a guided session
line: Record a guided session's screen on your Mac, and each snag and note on its card gets a 30-second clip and a still, and its filed issue gets them in its thread.
needs: control
---
On the call bar, **Record…** in a guided session picks the Mac you're
recording on. Record with macOS's screen recording (⌘⇧5) and save it to
Movies/Arugula. When the session ends, that Mac finds the recording and
cuts a clip around each snag and note. The clip runs from 20 seconds before
to 10 seconds after, with a still at its time, and is
cut on the Mac itself: the recording never leaves it, only the clips do. The card shows
each row's clips as players, a merged row shows all of its own, and filing a row
posts its clips in its new issue's thread. If the Mac can't find the
recording, the card says why. The Mac needs `ffmpeg`, or uses macOS's own
tools when it's missing. An agent on the Mac can mark a recording too, with
`guided_session`'s `recording` move and the file's path.
