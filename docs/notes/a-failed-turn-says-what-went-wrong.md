---
section: Changed
title: A failed turn says what went wrong and what to do
line: When an agent can't answer in chat because Claude Code is signed out, out of credit, rate limited or overloaded, its line says so and what to do next.
---
Before, the line gave the agent's raw error, such as "Authentication required. Open its pane.", and named a chief of staff by its project's id. Now it names the session the way people read it, for example "Chief of staff (Goblin Trading)", and says what's wrong:

- **Signed out:** "Claude Code on basil is signed out." The line's chip opens a terminal on that machine with `claude auth login` typed in but not run. Every Claude agent on the machine shares that sign-in, so signing in once mends them all. On a Cloud workspace the line points to Sign in with Claude on the workspace's page instead.
- **Out of credit, rate limited or overloaded:** says which. It says to add credit, or to ask again when the limit resets, or in a few minutes.
- **Anything else:** the error as it came, with "Open its pane".

The chip on a line about its own machine's pane no longer says "asleep", because the machine was awake to post it.
