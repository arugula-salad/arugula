---
section: Fixed
title: Agents use your Claude login over an exported key
line: An ANTHROPIC_API_KEY exported in your shell no longer overrides your Claude login in Claude Code agents, and each agent says which one it signs in with.
---
Claude Code agents now pick a credential as interactive Claude Code does. When
you're logged in to Claude, an `ANTHROPIC_API_KEY` from your `.zshrc` (or the
daemon's own environment) isn't passed to them, unless you chose that key over
your login in Claude Code. With no login, the key is how they sign in, as before.

Where an agent starts, its transcript says "Claude Code signs in with your Claude
login" or "with an API key". And an agent started after you edit `.zshrc`,
`.bashrc` or another rc file gets the edited environment, with no daemon restart.
