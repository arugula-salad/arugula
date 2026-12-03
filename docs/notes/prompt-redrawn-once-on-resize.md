---
section: Fixed
title: A pane resized at a prompt shows one prompt
line: A pane made narrower or wider while the shell sits at its prompt shows that prompt once, with no piece of it left above and the line before it kept.
headline: no
---
When a pane's width changed while bash sat at its prompt, the shell redrew the prompt for the new width, but the pane had already re-wrapped the old one. Narrowed until the prompt wrapped, the pane kept the old prompt's first row above the new one, and every window that opened the pane afterwards showed it (a phone first at 23 columns, then at 47, showed `priya@priya-mbp:~/src/g` above the prompt). Widened, the redraw went up one row too many and wrote over the line of output above the prompt. A pane now clears the prompt's line just before its width changes, keeping the rows it took, so the shell's redraw lands where the shell expects, as it does in the terminal in your browser.
