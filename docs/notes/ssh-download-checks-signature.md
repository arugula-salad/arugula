---
section: Fixed
title: Every daemon download checks the release's signature
line: "`arugula ssh` checks the release's signature before it installs Arugula on a box, and the Mac app's daemon hands on only to a newer copy signed by the app's team."
headline: no
---
When `arugula ssh` installs Arugula on a box that doesn't have it, the binaries it downloads are checked against the release's `SHA256SUMS`, and that file must now carry the release key's signature (`SHA256SUMS.sig`), as `arugulad update` and install.sh already require. Without a valid signature it installs nothing and says why.

On a Mac, the app's launch agent starts the daemon in the app, which hands on to a newer `arugulad` in `~/.local/bin`, where an update puts it. That copy must now be signed by the app's own Developer ID team, as the release's Mac builds are. Any other copy isn't run, not even to ask its version, and the app's own daemon carries on. A daemon you built yourself and put in `~/.local/bin` is no longer picked up by the app; run it on its own instead.
