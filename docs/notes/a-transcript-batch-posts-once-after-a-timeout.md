---
section: Fixed
title: A transcript batch posts once after a timeout
line: When control was slow, a call's transcript could show the same lines twice. A batch the daemon posts again after a timeout is now kept once.
---
The daemon posts a call's transcript in batches. When control stored a batch but its answer timed out, the daemon posted the batch again, so its lines showed twice. Each batch now carries a key made from what's in it. A batch that didn't post goes again as it was, under the same key, and control keeps a key's batch only once. A daemon from before this still posts as it did.
