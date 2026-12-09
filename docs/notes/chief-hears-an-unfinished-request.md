---
section: Fixed
title: Chief waits when your request stops short
line: Chief on a call now waits when you stop partway through a request, such as "Chief, can you check", instead of answering it as it is.
headline: no
---
Chief already waited longer when you stopped on a word like "and", "so" or "before". It now also asks LiveKit's turn detector, a small model that runs on your machine, whether you'd finished, and waits if either one says you hadn't. The model is fetched once, the first time Chief comes on a call. If it can't load, Chief goes by the word list alone.
