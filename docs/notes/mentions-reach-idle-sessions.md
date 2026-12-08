---
section: Fixed
title: Mentions say delivered only when a session took them
line: A Claude Code session idle for over a day kept hearing nothing while its mentions said delivered. Now its inbox hook waits a week, and after that a mention says queued and waits on a card.
headline: no
---
Claude Code ended `arugula inbox` after its hook's timeout of a day, and an idle
session started no other waiter until its next turn. Mentions for it queued
quietly while their senders saw `delivered`, until someone restarted the
session and they all came at once. The card now says why it's held: no
listener on that session, and how long it has been idle. Deliver sends it in.

Nothing changes your settings on its own. Run `arugula hooks install` again to
raise the inbox hook's timeout in your settings.json from a day to a week (it
changes only that, and only if yours is shorter). The Claude Code plugin has
the new timeout already.
