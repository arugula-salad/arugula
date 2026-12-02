---
section: Added
title: Agents wake on a schedule
line: "An agent can schedule its own wake-ups, such as daily at 8:47 in New York time, Mondays at 7:23 or once in an hour, with a prompt it stores, and they survive restarts."
---
`watch` kind `schedule` takes a five-field `cron` (`47 8 * * *`, `0 10-22/3 * * mon-fri`) or `at` (`in 1h`, `2026-12-03 14:00`), a `tz` (an IANA name like `America/New_York`, with its daylight saving time; the machine's own by default) and a `prompt`. The machine's daemon keeps it, with no Arugula account, tied to the session's name rather than one conversation. Each fire reaches the running session of that name as a follow-up that says it's scheduled, with the stored prompt. If no session of that name is running, or the machine was down, the fire waits and comes once when the session is back, never twice for one slot. `watch list` shows schedules with their next fire, and `watch cancel` with an id ends one. The chief of staff's recipe now uses schedules for its stand-ups, digests and pickup checks, in place of its alarm watch.
