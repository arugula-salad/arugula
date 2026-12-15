---
section: Changed
title: Merge says what it will do
line: A pull request's Merge sheet says whether Merge joins the branch's merge queue or merges it now, and by which method.
needs: control
headline: no
---
Before you confirm, the Merge sheet now says what will happen. On a branch with a merge queue, it says the PR joins that queue and merges when its group passes, by the queue's own method, and the button reads Add to the merge queue. Otherwise it says the PR merges into its base now, by the method you picked. Merge itself works as it did.
