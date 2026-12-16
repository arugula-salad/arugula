---
title: "\"this CLI signed in with a device key … run `arugula login` again\""
description: "A CLI signed in with `arugula login --device`, which Arugula no longer takes; sign in again."
area: "Control and sign-in"
---

# "this CLI signed in with a device key … run `arugula login` again"

## You see

`arugula --host NAME …` (or anything else that needs Arugula cloud) stops
with:

```
arugula: this CLI signed in with a device key (`arugula login --device`), which Arugula no longer takes: run `arugula login` again
```

## Why

The CLI was signed in with `arugula login --device` (or plain `arugula login`
before it signed in from a browser), as one of your account's devices, with a
key of its own. Arugula no longer takes device keys: a CLI signs in only with
a session from a browser, and reaches machines with machine tokens from
control. The old login (`cli-key` and `cli-control.json` in the CLI's config
dir) is still there, but it no longer counts as signed in.

## Do

`arugula login`, and click Allow in a browser that's signed in to Arugula
cloud. Signing in removes the old files; so does `arugula logout`.
