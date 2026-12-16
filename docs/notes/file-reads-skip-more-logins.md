---
section: Changed
title: File reads leave a few more logins alone
line: Files, `arugula fs` and agents' read_file leave a few more login files alone; docs/cli.md lists what they refuse.
headline: no
---
docs/cli.md's "What agents read without asking" lists it; `crates/arugulad/tests/integration/reads_refused.rs` pins it through `arugula mcp` and `arugula fs`.
