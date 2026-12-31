---
title: "An agent block won't start: its adapter couldn't be installed, or needs Node"
description: "The agent's ACP adapter couldn't be installed on the machine the block runs on, or that machine has no Node 20+."
area: "Agents and MCP"
---

# An agent block won't start: its adapter couldn't be installed, or needs Node

## You see

The block (or the chief of staff's tab) says one of:

```
the agent couldn't start: Claude Code needs Node 20+ on this machine. Install Node (nodejs.org, or `mise use -g node@22`), then start it again
```

```
the agent couldn't start: Claude Code's adapter couldn't be installed (npm install failed: …). Run `arugula setup claude` (or `npm install --prefix …`), then start it again
```

`arugula agent claude` says the first one before it opens a block.

## Why

An agent block doesn't run the agent's terminal program: it talks to the
agent through its ACP adapter, an npm package, on the machine the block
runs on. Having `claude` itself isn't enough. When the adapter isn't
there, the block's start installs it, with the same `npm install` that
`arugula setup claude` runs (Arugula #2426;
`crates/daemon/src/agent/adapters.rs`, `install`). That needs Node 20+
and its npm. Without them, or when npm fails, the block says why.

## Do

On the machine the block runs on, install Node if the block says so.
Then start the block again: it installs the adapter itself. If npm
failed, `arugula setup claude` (or `arugula setup codex`) runs the
install again and prints npm's error.
