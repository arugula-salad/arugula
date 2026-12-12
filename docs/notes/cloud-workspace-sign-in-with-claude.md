---
section: Added
title: Sign in with Claude on a cloud workspace
line: A cloud workspace's agents run on your own Claude plan or API key, set from the browser alone: create asks which, and Sign in with Claude runs on the workspace.
---
Creating a cloud workspace now asks whose login its agents use: **Sign in
with Claude** for a Claude Pro or Max plan, or **an API key** (Anthropic or
OpenAI). Arugula never pays for them.

Sign in with Claude needs nothing installed. Once the workspace is ready, its
page opens a sign-in link to claude.ai; you sign in there and paste back the
code claude.ai shows. The workspace runs Claude Code's own `claude
setup-token` for it, and the token becomes the project's Anthropic key. It is
kept sealed like a pasted key, and is never shown.

A workspace with no login says so at the top of its page. Codex takes an
OpenAI API key; signing in with ChatGPT isn't supported yet.
