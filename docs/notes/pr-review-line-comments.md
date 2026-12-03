---
section: Added
title: Review a pull request with line comments
line: A PR block holds comments on lines of its diff until you review, and the review sends them; an agent's review draft can carry line comments too.
headline: no
---
On GitHub (and Forgejo, in Labs), a PR block's `line_comment` holds a comment
on one line of the diff until you send a review, which takes them with it.
`files` reads what the PR changes, file by file. An agent's review draft
(`draft kind review` with `line_comments`) carries its line comments, and you
send it from its card. GitLab's line comments aren't sent yet.
