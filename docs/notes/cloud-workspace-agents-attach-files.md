---
section: Fixed
title: Cloud workspace agents post screenshots in their threads
line: An agent session on a Cloud workspace can attach files from its workspace, such as screenshots, to what it posts in its issue's thread.
needs: control
headline: no
---
`post_session_thread` takes `files`: paths on the workspace that the session's own user can read, relative to its checkout, each up to 10 MB and at most 10. Pictures show in the thread; other files show as file cards. Before this, screenshots a session made stayed on the workspace, where nobody could see them.
