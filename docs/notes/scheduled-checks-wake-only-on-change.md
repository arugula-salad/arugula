---
section: Added
title: Scheduled checks wake an agent only on a change
line: "An agent can have its machine run a command on a schedule, such as checking free disk every 15 minutes, with no model, and be woken only when the result changes."
---
`watch` kind `schedule` with a `cron` and a `check` (a shell command) runs the command at each slot in the user's login shell, from their home directory, for at most 60 seconds, with no model involved. The first run sets a baseline. After that, the session is woken with its stored prompt only when the command's exit code or output differs from the last run, and the message shows what it was and what it is now. The threshold goes in the command, for example `df -g / | awk 'NR==2{print ($4<20)?"low":"ok"}'`. The chief of staff's recipe uses checks for what no event tells it, such as free disk.
