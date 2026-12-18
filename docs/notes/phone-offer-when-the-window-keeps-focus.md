---
section: Fixed
title: Get this on your phone, when you really were away
line: The "This waited N min for you" toast now shows after a finished turn too, and when you were away even though the app's window kept focus, as an app in a VM or on a second screen does.
headline: no
---
The toast is for a machine you haven't signed in on, when something waited 5 minutes or more while you were away. Two cases didn't count before:

- **A finished turn.** Only a prompt counted. With Claude Code's hooks on, a turn ends as done rather than at a prompt, so the toast never came.
- **A window that kept its focus.** You count as away after 5 minutes with no key, click or scroll in the window. Before, the mouse merely passing over it started those 5 minutes again, so an app in a virtual machine, or one on another screen, almost never showed the toast.
