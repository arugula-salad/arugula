---
section: Added
title: Sign in to an agent's MCP servers from its block
line: An agent block shows each MCP server that needs a sign-in as "needs auth · Sign in", and Sign in opens the server's page in your browser.
---
Claude Code in an agent block has no `/mcp` screen, so a server that needed OAuth couldn't be signed in to from there. Now the block's strip lists each one. Sign in waits for the agent's turn to end, then Claude Code starts again on the same conversation with the server. The server's sign-in page opens, and the agent has the server once you finish. Finish the page in a browser on the agent's machine, since the page calls back to it there. A claude.ai connector signs in in claude.ai's settings, which its Sign in opens.
