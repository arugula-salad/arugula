---
section: Fixed
title: A prompt read off the screen says what it asks
line: Without Arugula's hooks, a Claude Code prompt in Needs you could say only "waiting for you to choose" when it was asking to run a command; it now says which command, once the prompt is drawn.
headline: no
---
Without the hooks, Arugula reads an agent's permission prompts off its screen,
and the first look at a prompt sets what its card in Needs you says. On a busy
machine, and on a Mac more than elsewhere, that look could land while Claude
Code was still drawing the prompt. The card then said "Claude Code is waiting
for you to choose", or took a line of the prompt for the command, and kept
saying it until you answered. Now the prompt is read again while it's up, and
its card changes to what it asks once that holds. The notification that went
out still has the first wording; you aren't notified again.
