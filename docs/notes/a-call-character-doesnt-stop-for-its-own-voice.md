---
section: Fixed
title: A character on a call doesn't stop for its own voice
line: On a call with someone on open speakers, a character could hear its own voice come back through their microphone and stop mid-sentence, as if they'd talked over it. It now knows its own words when they come back and keeps talking, and they no longer show in the transcript as that person's.
---
The browser's echo cancellation takes most of a character's voice out of your microphone, but not all of it. A line from someone's microphone that began while the character was speaking, and is mostly the words it was saying, in order, is now its own voice back: it isn't answered or written into the transcript. The first time that happens, the character may still stop once; after that, for a minute after the last echo from that microphone, only a line that person actually says stops it, a moment later than usual. A line of yours that shares a few of its words is still yours.
