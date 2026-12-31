---
section: Fixed
title: Text given to doc new is kept
line: An agent's doc new with a section's markdown now writes that text, as doc fill does, instead of leaving the section empty.
headline: no
---
`doc new` used to take each section's heading and intent only. Markdown an agent gave for a section was dropped without a word, and the section stayed pending. It's now written the way `doc fill` writes it, with the same checks, and for a team's Doc it's kept on Arugula. The answer says which sections were written and which are left to fill. A section field `doc new` doesn't know is now refused rather than ignored.
