---
section: Fixed
title: iPhone: Chat keeps its last rooms list when the app opens on a locked phone
line: On an iPhone, Chat's last rooms list is kept and read even when the app starts or refreshes while the phone is locked, for a notification or a call.
headline: no
---
The iPhone app kept Chat's last rooms list in a file only readable while the phone was unlocked. When the app started or refreshed with the phone locked, for a notification or a call, it couldn't save the list or read it back, and Chat showed the skeleton instead of the rooms it had. The list is now readable from the first unlock after the phone restarts, like the app's other files, and a list the app can't read yet is read again once it can.
