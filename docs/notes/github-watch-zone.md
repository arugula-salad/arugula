---
section: Fixed
title: A chief of staff's GitHub doorbells keep to its zone
line: The chief of staff's GitHub watches ring only for repos linked to its zone's projects, not another team's.
headline: no
---
A watch on a `github.*` event takes `scope` `zone`: it covers the repos linked to the projects of the zone, the ones the watching session's character is a member of. Without a scope it still covers every linked repo you can read, as before. A GitHub event's `project` is its repo's, so a watch may also match on `project`. The chief of staff's `github.pr.ready`, `github.check.failed` and `github.branch.green` doorbells take `scope` `zone`. It works once the cloud's server release is out.
