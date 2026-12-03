---
section: Added
title: A failed check says why it failed
line: A failed check's event names its workflow and job and a class (Dependabot, merge queue, infra, rerun, test or unknown), and the chief of staff says them when main goes red.
headline: no
---
`github.check.failed` carries `workflow`, `job`, `attempt` and `class`, and a watch can match on each, such as `{"heads": "main", "class": "test"}`. The class is `dependabot` for a Dependabot branch or Dependabot's own update job, `merge_queue` for a merge group's, `infra` for a failed setup step (the runner, containers, a registry login, the checkout) or a job that failed with no failed step (a lost runner, or GitHub's 5xx or outage), `rerun` for a second attempt or later, `test` for a job or step that tests, and otherwise `unknown`. A fork's check gets its class but not its names. These fields fill in once the cloud's server release is out.
