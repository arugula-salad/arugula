---
section: Fixed
title: A board start that fails frees its slot
line: When a lead's agent start fails (a worktree git refused, a machine that couldn't be reached), the board's grant frees that slot at once, so the next start isn't refused.
headline: no
---
A worktree that fails because another git holds a ref locked is tried once
more before the start gives up.
