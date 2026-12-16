---
section: Removed
title: The CLI signs in from a browser only
line: A CLI signed in with `arugula login --device` has to run `arugula login` again, and `--device` is gone.
---
`arugula login` signs the CLI in from a browser, and every `--host NAME` reaches its machine with a machine token. `--device` and `--account` are gone, and so is joining as a device when Arugula cloud is too old for a CLI's session: `arugula login` says Arugula cloud needs updating instead.

A CLI still signed in with a device key isn't signed in any more. Anything that needs Arugula cloud says to run `arugula login` again, and that login, or `arugula logout`, removes the old key.
