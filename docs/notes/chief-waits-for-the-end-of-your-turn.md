---
section: Fixed
title: Chief waits for you to finish before it answers on a call
line: Chief on a call no longer jumps in when you pause mid-sentence: it answers your whole thought once, and waits longer when you stop on "and", "so" or "um".
headline: no
---
A character on a call answered each line as soon as you'd been quiet for half a second, so a breath mid-sentence cut you off ("…how long you wait before") and one request said in two breaths became two answers and two hand-offs. It now holds what you say until you've been quiet for 1.2 seconds, joins on whatever you say next, and answers the whole thing once. When you stop on a word that leaves the thought open ("and", "but", "so", "before", "um", a trailing "…"), it waits 2.5 seconds. The transcript still shows your lines as they were heard. The worker's log, `calls/transcriber-<room>.log` in the state directory, now records each pause and how long each turn was held, for tuning these waits.
