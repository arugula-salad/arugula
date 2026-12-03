---
section: Fixed
title: Remote input off doesn't hold your Mac's own app
line: With remote input off, the desktop app still answers and types into its own machine's sessions; other devices stay viewers.
---
The desktop app now carries its window's channel to its own machine itself,
on loopback, with a key only the app can make from the daemon's local token,
so that machine counts it as one of its own windows. Every other device, and
every channel through control, is still a viewer while remote input is off.
It needs this release's daemon, desktop app and Arugula cloud.
