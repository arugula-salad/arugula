---
section: Fixed
title: Cloud workspace sessions build with submodules
line: An agent session on a Cloud workspace gets its repo's submodules, and a parked session gives its build space back to the others.
headline: no
---
A session's checkout now fetches its repo's submodules, so a repo that builds from one (such as one pinning another repo) builds there. One that can't be fetched is named in the session's first prompt. A session that sits idle long enough to park drops its build directories, which the box's other sessions need on a shared disk; its checkout and conversation stay.
