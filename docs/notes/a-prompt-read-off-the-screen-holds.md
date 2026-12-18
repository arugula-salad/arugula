---
section: Fixed
title: Prompts read off the screen reach Needs you every time
line: Without Arugula's hooks, a Claude Code permission prompt that comes straight after another one you answered now shows in Needs you, and a prompt being redrawn no longer leaves it for a moment.
headline: no
---
Without the hooks, Arugula reads an agent's permission prompts off its screen.
When Claude Code ran two commands at once, answering the first prompt in
Arugula put the second straight up. The pane went idle and the second prompt
never showed in Needs you, so the agent sat waiting with nothing telling you.
Now the prompt that comes up after an answer is a new one, and wants you.

A look that landed while an agent redrew its prompt (when its window was
resized, say) could also take it for working, so the pane left Needs you and
came back, and a phone could be notified twice. Leaving a prompt now has to
hold for a moment first, as going idle already did. A prompt answered in
another terminal shows as working a fraction of a second later than before;
one answered in Arugula clears Needs you at once, as it did.
