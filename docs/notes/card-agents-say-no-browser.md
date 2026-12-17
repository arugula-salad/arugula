---
section: Fixed
title: A card's agent says up front that it has no browser
line: A start or task card says the agent it starts has no browser, and a task's agent is told to hand any browser steps to you as a to-do.
headline: no
---
An agent started from a start or task card doesn't have Claude in Chrome, so it can't open or drive web pages. Until now nothing said so: a task's agent learned it only when it tried to use Chrome. Now the card says, on the web and in the phone apps, "No browser: it can't use your Chrome, so it hands any browser steps to you." A task's agent is told the same in its first prompt. When the task needs a browser step, it adds a to-do for you saying what to open, what to do there and what to check, and it does the rest.
