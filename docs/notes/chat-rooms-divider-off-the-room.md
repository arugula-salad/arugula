---
section: Fixed
title: Chat's rooms divider leaves the room's left edge alone
line: In Chat, a click at the very left of a room's header or messages reaches the room again, not the rooms list's resize handle.
headline: no
---
The handle between the rooms list and the room you're reading had grown to straddle that edge, so the room's first dozen pixels started a resize instead of taking the click: a press there didn't close an open message menu. The handle now sits on the rooms list's side, with its line on the border between them, and is still wide enough to grab and drag.
