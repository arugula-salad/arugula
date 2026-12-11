---
section: Fixed
title: A call no longer wrongly says it couldn't pass a request on
line: When you ask a character on a call to do something, it no longer says "I couldn't pass that on just now" and then gives the answer anyway. Two requests in a row both go through.
---
A character on a call hands requests it can't handle live to its session. Until now it said "I couldn't pass that on just now." in two cases where the request still went through, and the session's answer followed a few seconds later. The first case was a hand-off that took more than a few seconds to post. The second was a request made while another was still being handed on.

Now the second request waits for the first and then goes through. A slow hand-off gets "One sec.", and the answer is read out when it comes. "I couldn't pass that on just now." is said only when the request really didn't go through, at the next pause in the talk.
