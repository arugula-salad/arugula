---
section: Fixed
title: A prompt read off the screen stays in Needs you while it's redrawn
line: A Claude Code or Codex waiting at a prompt, without Arugula's hooks, no longer leaves Needs you for a moment when its screen is redrawn, and no longer notifies you twice for one prompt.
headline: no
---
Without the hooks, Arugula reads an agent's permission prompt off its screen.
A look that landed while the agent redrew the prompt (when its window was
resized, say) could take it for working, so the pane left Needs you and came
back, and a phone could be notified a second time. Leaving the prompt now has
to hold for a moment first, as going idle already did. When the prompt is
answered somewhere other than Arugula, the pane shows it working a fraction of
a second later than before; an answer typed in Arugula still clears it at
once.
