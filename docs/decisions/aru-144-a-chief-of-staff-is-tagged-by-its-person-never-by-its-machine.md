---
schema: 1
id: "aru-144"
title: "A chief of staff is tagged by its person, never by its machine"
state: "decided"
area: "Agents and blocks"
source:
  via: "cli"
question: "A chief of staff runs on one of its person's machines (dust, or a Cloud workspace) and moves between them. How does chat name it: by the machine it runs on (`@dust/cos`), or by the person whose it is? And how do you reach someone else's?"
options:
  - id: "a"
    label: "By account plus role: `@cos` is yours, `@<person>/cos` is theirs"
    how: "A tag resolves at send time to the session leading that account's staff room in the room's project. The @ menu offers \"Jake's chief of staff\" right under \"Jake\", and the tag carries Jake's account (`ChatTag::Cos { account }`). Machine-prefixed session tags leave the menu's defaults: they show once you type a machine's name. Old `@dust/cos` and lead-session chips are drawn as the role."
    tradeoff: "A second written form (`@jake/cos`) beside `@<machine>/cos`. Where a person's word and a machine's name clash, the person wins, as a bare `@word` already did, so that machine's chief of staff is reached as its owner's (`@<owner>/cos`)."
  - id: "b"
    label: "By machine, as today"
    how: "`@dust/cos` keeps naming the chief of staff on dust; the menu lists every machine and its sessions."
    tradeoff: "Where a chief of staff runs leaks into how you address it, and a tag written before a move names the wrong machine."
  - id: "c"
    label: "A chief of staff gets a name of its own (`@aarons-cos`)"
    how: "Each chief of staff is given a handle when it's made, and tags use that."
    tradeoff: "A new namespace to keep unique and rename, for something the person's own word already names."
choice:
  option: "a"
  reason: "A chief of staff is a role of a person in a project. Naming it by its machine meant knowing where it runs, and a tag written before a move named the wrong machine. Aaron answered \"Build it as proposed\" on the board ask (2026-11-30), with no mention for the person whose chief of staff is tagged."
rejected:
  - option: "b"
    why: "It is what Aaron asked to stop: the machine prefix in the menu and on chips."
  - option: "c"
    why: "The person's own @ word already names them; a second handle adds nothing."
supersedes: []
evidence:
  - title: "Arugula #1653 (a chief of staff belongs to a person), #1522 and #1536 (tags by id), #1515 (`@cos`)"
  - title: "Board: Design lift (web), its channel seq 460 and 479–481"
decided_by: "aaronbiller"
decided_on: "2026-11-30"
reviews: []
constrains:
  - "path:crates/control-wire/src/chat.rs"
  - "path:web/src/shared/chat/tags.ts"
  - "path:web/src/shared/chat/agents.ts"
  - "path:web/src/shared/chat/room.tsx"
---

# A chief of staff is tagged by its person, never by its machine

A chief of staff runs on one of its person's machines and moves between
them: dust today, a Cloud workspace tomorrow. Chat used to name it by where
it ran (`@dust/cos`, `@dust/chief-of-staff-prj-…`), and the @ menu listed
every machine and its sessions before you'd typed a letter.

## Decided: option (a)

- **`@cos`** is your own chief of staff. It is offered in every room's @
  menu, not only #agents and a board's channel.
- **`@<person>/cos`** is that person's, by their @ word (login, name or
  roster word). The @ menu offers "Jake's chief of staff" right under
  "Jake" whenever Jake has a chief of staff in the project, greyed while
  its machine is asleep. The chip reads "@Jake's chief of staff".
- **By account plus role.** The tag carries the person's account
  (`ChatTag::Cos { account }`; none means the poster's). Control resolves
  it when the post is sent to the session leading that account's staff
  room in the project, wherever that runs now. A chief of staff that moves
  machines keeps every tag.
- **No mention for the person.** `@jake/cos` reaches Jake's chief of staff
  only. It doesn't notify Jake.
- **Delivery is unchanged.** A post for a chief of staff that is asleep
  waits for it, as before.
- **Machine prefixes leave the defaults.** With nothing typed, the @ menu
  shows no machine and no session. Typing part of a machine's name offers
  the machine. Its sessions show after `machine/`.
- **Name clashes.** A person's word wins over a machine called the same,
  in the menu (the machine isn't offered) and in a post, with or without
  the tag. That's how a bare `@word` already resolved: before this, an
  `@<word>/cos` that clashed mentioned the person and told the machine
  nothing. The tag's account is checked against the room's people and the
  post's text.
- **Old chips** that name a chief of staff's session (`@dust/cos`,
  `@dust/chief-of-staff-prj-…`) are drawn as "@Aaron's chief of staff" (the
  machine's owner's), and a board lead's session as "@Design lift lead".
  This is display only. The text stays as written and still delivers as it
  did.

Leads stay `@<board>`, by the board's id (#1522).
