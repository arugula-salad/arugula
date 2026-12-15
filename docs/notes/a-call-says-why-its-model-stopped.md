---
section: Fixed
title: A call says why its model stopped, and what it never said
line: A character on a call now tries again when its model stumbles, says plainly when it has hit a usage limit or lost its model, and marks in the thread each answer the call never heard.
headline: no
---
A brief model error on a call (an overloaded model, a dropped connection) no longer makes a character say "my model isn't set up on this machine" and go quiet. It now tries again, and if it still can't answer, it hands the question to its session and says "One sec." When the account has hit its usage limit, the character says once "I've hit my usage limit; I can't answer until it resets." When its model is gone for another reason (no login, no `claude`), it says once "My model has stopped answering, so I'll answer in the thread instead." and hands each question after that to its session. While something it handed on is still being worked on, it no longer answers "nothing has come in" from what happened since it joined; it says "One sec." and hands that question on too. When the call ends, each hand-off whose answer the call never heard says "Not said on the call." in its thread.
