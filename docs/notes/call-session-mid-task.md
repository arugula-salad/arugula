---
section: Changed
title: A call says when the session it hands to is mid-task
line: When you ask a character on a call to do something while its session is busy, it now says "I'm mid-task; I'll answer when this step is done." instead of "One sec.", and reads the answer out when it comes.
---
A character on a call hands requests it can't handle live to its session. A session in the middle of a turn picks the request up only once its current step ends. Until now the call heard "One sec." and then could hear nothing for minutes.

Now, when the session is working, the call hears "I'm mid-task; I'll answer when this step is done." The answer is still waited for, for up to 10 minutes, and read out at the next pause in the talk when it comes. If it comes later than that, it's in the call's thread. A session that isn't busy still gets "One sec.".
