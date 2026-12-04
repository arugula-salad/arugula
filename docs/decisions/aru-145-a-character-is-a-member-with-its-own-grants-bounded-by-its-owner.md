---
schema: 1
id: "aru-145"
title: "A character is a member with its own grants, bounded by its owner"
state: "decided"
area: "Agents and blocks"
source:
  via: "cli"
question: "A chief of staff becomes the first character: a named agent people can start, tag and reuse. Is a character a template with a span (one project, Personal counted as one, or everywhere), or a member-like principal with its own grants in each project it's added to? And what memory may it carry from one project to another?"
options:
  - id: "a"
    label: "A member-like principal (`chr_…`) with grants per project, grouped into zones by owner"
    how: "A character is like an agent grant token (M230) plus a recipe, a home and a session: it holds grants per project (`grants.subject_kind = 'character'`), never past its owner's role. Projects group into zones by their existing owner (one team, or one account). One session, home and notes Doc per (character, zone); only the owner-written profile crosses zones."
    tradeoff: "A second migration and a character credential on the wire (a per (character, zone) token), so the platform checks the character's grants, not the machine's."
  - id: "b"
    label: "A template with a span: `project` (Personal counts as one) or `everywhere`"
    how: "A `characters` row carries `span`. A character acts with its machine's grants plus the template's Alone list."
    tradeoff: "A second, weaker grants system that special-cases Personal, and no answer for a character reused across clients without migrating rows, routing and homes again."
choice:
  option: "a"
  reason: "Cloud already has this principal in agent grant tokens: grants per project, shown in Access, revocable by project owners, bounded by the owner's role, dropped when the owner leaves a team. Zones come from data that already exists, so Personal needs no special case, and they stop one client's notes reaching another. Aaron and Jake agreed it on 2026-12-03: \"There's some tech to work out, but this is the way we'd like it to work.\""
rejected:
  - option: "b"
    why: "It hard-codes Personal and would need a second migration once a character needs its own grants in more than one project."
supersedes: []
evidence:
  - title: "Doc: Characters: named agents (scope), sections \"Decisions (Aaron and Jake, Dec 3)\" and \"Model B: character as member\""
    url: "https://app.arugula.io/p/prj_3e5d802cb4b08d43074df6c32f5344c1/docs/pdc_26009fb0c1938f1bf57ac306c50ee6b7"
  - title: "Arugula #1901"
    url: "https://app.arugula.io/issues/iss_bdf249936c75c131a9b87cc93f382d1e"
decided_by: "aaronbiller"
decided_on: "2026-12-03"
reviews: []
constrains:
  - "aru-144"
  - "aru-073"
  - "path:crates/control-wire/src/sessions.rs"
  - "path:crates/daemon/src/chief.rs"
  - "path:crates/arugulad-control-tools/src/characters/cos.md"
  - "path:crates/proto/src/characters.rs"
---

# A character is a member with its own grants, bounded by its owner

A chief of staff is the first character: a named agent with a recipe, a
home room and a running session. Jake asked for characters to be closer to
a class of user: added to any number of projects, with their own grants
there, and reusable from a hobby project in a work one, or across a
consultancy's clients.

## Decided: option (a)

- **A principal.** A character is `chr_…`: a template, an owner (a person
  or a team), a handle and a display name. It's in a project when it holds
  live grants there. Its grants differ per project and never reach past
  its owner's role (`agent_may`, "Grants, not impersonation"). Project
  owners see it in Access and can revoke it. When its owner leaves a team,
  its grants there go.
- **Zones, with no Personal case.** A project's zone is its owner: one
  team's projects, or one account's. It's derived, never stored. Personal
  is the zone whose owner is an account.
- **One memory per (character, zone).** A character runs as several
  sessions, one per zone it's active in, sharing that zone's home, notes
  and awareness. Memory the agent writes never crosses zones. Only the
  owner-written profile does.
- **One CoS per person per team**, across the team projects they add it
  to. A person's personal CoS covers all their personal projects.
- **A team can disallow shared characters** in its settings (allowed by
  default). Then only the team's own characters join its projects.
- **A project that disallows shared agents gets its own CoS**, scoped to
  that project, with its own memory.
- **Tagged by owner and handle, never by machine.** This extends aru-144:
  `@cos` and `@<person>/cos` as before, and other characters by
  `@handle` or `@<owner>/handle`. A character's calls carry its own
  credential, so the machine it runs on adds no grants.

Today's chief of staff becomes a character in place: its staff rooms,
session names, `@cos`, notes and schedules stay as they are.
