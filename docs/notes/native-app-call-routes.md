---
section: Added
title: The iPhone app may join a room's voice call
line: Control lets the native app ask for a room's call token and bring a character on, as the page does, and start your chief of staff's call in one request.
needs: control
headline: no
---
The call routes (`/api/chat/rooms/{id}/call` and its `call/characters`) take a native app's session with the same checks as the page's. A new `POST /api/chat/projects/{project}/staff/call` finds or makes your staff room, answers a token for its call and adds your chief of staff when it isn't on, so the app's call button and Action Button need one round trip before you talk. Asked again, it's the same call. The app's call bar itself comes next (Arugula #2177).
