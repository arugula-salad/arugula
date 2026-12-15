---
section: Fixed
title: A call's transcript posts each line once
line: On a call joined from two tabs or devices, what you said was posted twice in the call's transcript. Each line now posts once.
---
Each join publishes its own microphone, and the call's transcriber heard every one, so a person on a laptop and a phone, or in two tabs, had each turn transcribed once per join. Now a turn of theirs that overlaps one of theirs already heard is dropped before it's transcribed, and the daemon posts a line only once for each speaker and time. Someone talking over you is still transcribed.
