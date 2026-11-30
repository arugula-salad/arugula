---
section: Added
title: doc new can make a private Doc in a team's project
line: doc new takes private: true to keep a Doc on this machine for your person only, even in a team's project; doc move says a pdc_ Doc stays in its project.
headline: no
---
An agent in a team's project can now make a Doc only its person sees, with `private: true` on `doc new`: it is kept in this machine's library, never the team's, and `show kind place` puts it on the person's Overview, where it says it is kept on that machine and opens there. A team machine refuses it, since its Docs are the team's. `doc move` given a team Doc's `pdc_` id now says that Doc stays in its project, instead of "isn't a Doc id".
