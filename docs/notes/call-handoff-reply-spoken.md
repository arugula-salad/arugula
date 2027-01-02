---
section: Fixed
title: A call says every answer to a question it handed on
line: When the chief of staff answers a question the call handed it, the call says the answer. If the talk has moved on, it says an answer came in, and "read it" reads it out.
---
Arugula #2358. On a call, a question the talker can't answer live goes to the chief of staff's session, and its answer is said when the talk pauses. Before this fix, an answer could land in the call's chat and never be spoken, so you asked again.

- The answer was matched to its question by the words they share. A misheard question ("why is ActionB a big build?") shares none, so the answer was tied to an earlier question, the talk looked to have moved on, and it wasn't said. Now the daemon tells the call which question each answer is for.
- When the talk has really moved on from an answer, the call no longer stays silent. It says "the answer to your earlier question came in. Say read it to hear it.", and a short "read it" within two minutes reads the whole answer. An answer that was already said on the call still isn't said again.
