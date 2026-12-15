---
section: Fixed
title: A new desktop install starts on the newest daemon
line: The desktop app's first start installs the newest arugulad release, not the older copy it carries, so it opens on Your work with no Update waiting.
---
The desktop app carries the arugulad that was newest when the app was built, and daemon releases come out more often than the app's. A fresh download used to install that copy, so its first window came from an older release and offered Update straight away. On a machine with no arugulad yet, the app now gets the newest release while its setup page is up, checked against the release's signed sums. On a Mac it keeps the download in Application Support and runs it only when it carries Arugula's own Developer ID signature, as the app's copy does; nothing is copied into a hidden folder and no quarantine flag is removed. Offline, when it doesn't come within a minute, or when the release isn't signed, the app installs its own copy as before, and that daemon offers its update. This ships in the next desktop app release.
