---
section: Fixed
title: An agent's chat files can be bigger than 1 MB
line: post_thread's files take up to 100 MB each on Arugula cloud, as a person's do, where any file over 1 MB used to fail.
headline: no
---
An agent's file in chat used to go up signed in one request, and Arugula cloud takes at most 1 MB in a signed request, so a screenshot of a few MB failed with "a signed request's body is at most 1 MB". Now the agent's machine asks Arugula cloud for a one-time upload first and sends the file there, so a file can be as big as one a person attaches: 100 MB on Arugula cloud. A file past the limit is refused before any of it is sent, and the message names the limit. Until Arugula cloud is updated, files of up to 1 MB still go up as before, and a bigger one is refused with that limit named.
