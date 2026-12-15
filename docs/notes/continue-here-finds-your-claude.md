---
section: Fixed
title: Continue here finds claude and codex on your PATH
line: Continue here, Move here and a restart that resumes a conversation find claude and codex wherever your terminal does, even when only ~/.zshrc or ~/.bashrc puts them on PATH (nvm, fnm, volta).
---
Before, they ran in a login shell that never reads `~/.zshrc`, so a `claude`
installed with nvm, fnm or volta, or a `~/.local/bin` added there, wasn't found
and the tab said `command not found: claude`. Now the agent's shell reads your rc
files as a new terminal tab does. Nothing to set up.
