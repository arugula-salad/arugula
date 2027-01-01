# Arugula control: keys, channels and the relay

Written 2026-10-01, from the control spike ([spikes/s15-control](../spikes/s15-control/README.md)),
as the design of accounts and devices, the relay, teams and push. Its
promise was **control can refuse service, but it can't read.** That promise
is gone: since
[aru-141](decisions/aru-141-machines-trust-control-the-hub-s-tokens-replace-device-keys.md)
(2026-11-13), control decides who reaches a machine.
[What control can do to your machines](#what-control-can-do-to-your-machines)
says what's true now. The sections after it describe device keys, which are
still in the code and still let older clients in until they're deleted
(#1007); nothing in them keeps control out any more. The platform plane,
what has to exist while every machine is asleep (chat, Cloud workspaces,
Shared Docs, billing), is held in control, much of it in plain text.
[What control stores](#what-control-stores) lists every table.

## What control can do to your machines

**Control can read the terminal traffic it relays, and it can let anyone,
itself included, open a shell on any machine an account reaches.** So can
whoever runs control, breaks into it or steals a signed-in session. Every
page and the CLI reach a machine with a **machine token** that control
signs: it names a person's account, one machine and one role, and the
machine lets in whoever presents it. Today the channel is still encrypted
to the machine's key, but control hands that key out, so the encryption
doesn't keep control out; once the device-key code is deleted (#1007),
terminal traffic is TLS to the relay.

- **What control keeps.** It's built to keep none of the terminal bytes it
  relays: they pass through its memory and aren't written to its database,
  its logs or a bucket ([Never stored](#never-stored)). It does keep who
  connected to which machine, and when. Two things from a pane are stored,
  by choice: the lines a person quotes into chat ([Chat](#chat)), and a
  hosted workspace's run logs ([Who else sees it](#who-else-sees-it)).
- **What a machine checks itself**
  (`crates/daemon/src/machine_token.rs`, `verify` and `Verifier::take`;
  the claims in `crates/control-wire/src/machine_token.rs`):
  - control's signature, against the keys control publishes;
  - that the token is for this machine and no other;
  - its life: control makes tokens for five minutes, and the machine
    refuses one made to last more than ten;
  - that it hasn't been used before: each token opens one channel;
  - the role: a viewer's token can't type on any machine
    (`crates/daemon/src/e2e.rs`, `token_grant`).

  A block's frame gets a **block grant** instead (#1001,
  [Block channels](#block-channels)): the same checks but for
  `use: "block"`, so neither passes for the other, narrowed to one block
  and bound to the frame's one-off key, and only for a role that gets in
  as the machine's owner.

  A deploy's box refuses every token, whatever control says (#2510).
- **What the machine keeps for you.** Each remote session it accepts, by
  token or device key, through the relay or a direct path, is a line in
  `remote-sessions.jsonl` in its state directory: the account and login,
  the role, the path, when it opened, and how long it lasted
  (`crates/daemon/src/remote_log.rs`). A token also names the sign-in it
  came from, by the short id the account's list of sign-ins shows
  (`sid`), and how that signed in (`via`: `browser`, `cli`, `app` for the
  desktop app's window, or `phone`), and the line keeps both: its owner
  can tell a session of a copied sign-in from their own and end that
  sign-in. The machine has only control's word for them, as for the rest
  of the token. Its owner reads it on the machine's
  Settings page, under Remote sessions (`GET /api/remote-sessions`, which
  refuses anyone but the owner), or with `arugulad sharing log` on the
  machine. A daemon that starts where the log has lines writes a `start`
  line first, so a session the one before it left open reads as ended.
- **What only the machine can turn off.** `arugulad sharing remote-input
  off`, run on the machine, makes everyone who comes with a machine token
  a viewer: nothing raises them past one while it's off, not the team's
  roster, not a session shared with them or their team
  (`acl::Hold::viewer_only`). Other people's devices are viewers too (a
  team's roster, which says whose devices get in, is control's word); only
  the devices of the machine's own account, which chain to the root it
  pinned when it joined, are as they were. A channel that opened while it
  was on closes and comes back as a viewer's. The machine's owner (whoever
  would get in as the owner with it on) watches every session on the
  machine, team or not, and types into none (Arugula #1210,
  `acl::Hold::owner_watching`); before, a personal machine showed them
  nothing.
  It's in `sharing.json` (`remote_input`), and nothing that comes through
  control can turn it back on (`crates/proto/src/sharing.rs`,
  `remote_input`). It's set on the machine only: `arugulad sharing
  remote-input`, or `arugulad join --remote-input on|off` (or
  `ARUGULA_REMOTE_INPUT`). Nothing asks before sign-in: a join nobody
  answered turns it off, on the account's own machine as on a team's, as
  the join is saved and before `control.json` is, so its owner watches
  from their phone until they turn it on there; a move into a team on
  control's refresh turns it off too, before the move is saved
  (`control::remote_input_as_moved`), while one set before keeps what it
  has (`sharing::joined_sets`, `control::remote_input_as_joined`; Arugula
  #2320). Hosted workspaces enroll another way and aren't touched by
  either. `POST /api/setup/control`
  takes `remote_input` only at the machine and refuses it through control
  or the tailnet (`Cx::at_the_machine`), joined or not. The phone offer
  (*Get this on your phone*) sends `remote_input: true` once a join to the
  owner's own account lands: asked for at the machine, it's the owner's
  yes to typing from their phone, and its card says it turned it on. A
  team's machine, or a page the daemon refuses it from, stays as it was,
  and the card says how to turn it on (`web/src/shell/ui/phone-offer.tsx`).
  The machine menu says which way it is (`/api/host`'s
  `features.remote_input`), and so does Settings, under Remote sessions.
- **A team's members, roles, invites and lock are control's** (#1005). An
  owner signed in on control's page changes them with no device's
  signature: control writes the roster version, the invite link or the
  lock on its word (`by` and `sig` empty; `Roster::on_controls_word`), and
  takes one only from an owner on its page, never a CLI's login. A team's
  machines, and those a session was shared with, take control's newest
  version of the roster whoever signed it, and its lock as control says
  (#2334, `control::newer_roster`), and a
  machine token's role comes from control's latest roster when it's made;
  on a machine, a token's role stands in for the roster's while its
  channel is open. When that changes, or the sign-in a token was made
  under ends (its `sid`), control says `tokens.ended` on the machine's
  relay socket (`machine_token::TokensEnded`): the machine closes the
  channels those tokens opened, direct ones too, and takes none of them
  again, and a client still let in opens a new one with a new token
  (Arugula #2311). Someone with no device key is listed with the root
  `-`, which no device chains to. A page that is one of the account's
  devices still signs changes on top of versions it checked, so machines
  from before #1005 keep following the team until it takes a version on
  control's word; those stop there, and need this release.
- **Signing in is the whole flow** (#1004). No page asks another device
  to approve it, and since #1007 no page makes or keeps a device key:
  every page reaches machines with machine tokens, a control that signs
  none (a dev or test hub) included, and deletes the keys a page from
  before kept. Nothing approves a device: an older CLI's join
  (`arugula login --device`) is pointed at `arugula login --browser`, and
  an older phone app's at a newer app. The CLI has no `--device` any more
  (#1007): it signs in only from a browser.
  Plain `arugula login` signs in from a browser (#1151), with a CLI's own
  kind of session (#1018): control lets it reach what a CLI device's
  signature reaches and refuses it every route that only the page calls
  (approvals, passkeys, devices, joins, teams' members, invites and lock,
  machine moves and shares, deploy approvals, standing run grants), since
  an agent on its machine can read its file. Removing a machine from such
  a page is control's word too (`DELETE /api/daemons/{id}`, #1017).
- **What still needs you, not control.** Passkeys approve deploys, standing
  run grants and owner changes: a user-verified assertion over the
  action's bytes ([aru-126](decisions/aru-126-device-keys-are-the-machine-plane-s-passkeys-approve.md)).
  An agent holds no passkey, so it never approves them.
- **Read-only links keep their own keys:** a one-off key in the link's
  fragment, which the machine lists as a viewer of one session until the
  link expires ([Read-only links](#read-only-links)). Control never gets
  that key; what the link shows passes through the relay like any other
  channel.
- **Keeping control out.** A daemon's own page (`http://127.0.0.1:7681`, or
  its tailnet name) and `arugula attach` on the machine don't go through
  control. A machine that never joined, or that ran `arugulad leave`, has
  nothing to do with it.

These limit a stolen token or session; they don't stop control. That's the
trade aru-141 made: signing in is enough to reach your machines, with no
device to approve, in exchange for trusting control with them.

## Device keys, retired

**Machine tokens decide who reaches a machine; passkeys decide what a
person meant.** Device keys did the first job until #1007: each browser,
phone, terminal, desktop app window and machine had a key pair, and a
machine let in only keys whose certificates chained back to the account's
first device (the *root*)
([aru-056](decisions/aru-056-trust-is-a-chain-of-device-approvals.md)).
Since aru-141 control decides who reaches a machine, and the device code
is going in steps:

- **Machines** (#2308): a device's key alone gets in nowhere, a browser's,
  a CLI's or another machine's, and no block grant a device signed counts.
  A machine that pinned an account's root loads as joined on control's
  word. A hosted box takes its delegation on control's word.
- **The CLI** (#2308) signs in with a session only; `--device` is gone.
- **The web client and desktop app** (#2309) make and keep no device key,
  and delete the ones a browser from before kept.
- **Standing run grants** (#2309): a v1 grant, signed with a browser's
  device key, and a device's revoke count on no box. Both still parse, for
  the history the platform keeps ([Runs on hosted
  machines](#runs-on-hosted-machines-the-standing-project-grant)).
- **Control** (#2310) issues, approves and accepts no device, and
  `devices`, `revocations`, `recovery_uses` and `turned_down` are gone
  (`native_devices` stays, so a code-paired app is told its pairing
  ended). What they held is frozen in `retained_certs`,
  never added to, and still sent to daemons. A machine's removal
  stays in `machine_removals`, for its 410.
- **Rosters and locks on machines** (#2334): a machine takes a team's
  roster on control's word, its own team's and those of teams sessions
  were shared with: control's newest well-formed version of that team,
  when it's newer than the one held, with no walk from version 1 and no
  certificates. It keeps no certificates or removals of members, and no
  owner's signed lock; it goes by control's `locked`. Control still sends
  certificates in its team, teams and peers answers; machines don't read
  them.
- **The join's secret isn't a device key.** A machine still checks the
  MAC over its join secret (`cert::join_mac_ok`, `cert::one_click_mac_ok`,
  [Joining](#joining-a-machine-the-secret-in-its-link)): the secret is
  the machine's own, made at join and shown only in its link, and it stops
  control adding the machine to an account of its own.
- **The chain code** (#2334) is gone from `crates/e2e`: evaluating an
  account's certificates back to its root, who may sign which roster
  version, lock, move, invite or team join, a client accepting a hosted
  machine by its delegation's signer, a push subscription's signer, a
  machine's `checkpoint` of what it checked, and v1's builders for grants,
  revokes, delegations and deploy approvals. The types stay, as data: control still stores and sends
  certificates, revocations, rosters, locks and delegations, and parses
  v1 grants and approvals from its history.

Passkeys do the second job, unchanged: approving a deploy, granting a
project standing runs and changing a team's owners each take one
user-verified assertion over the action's bytes, whatever device you're on
([aru-126](decisions/aru-126-device-keys-are-the-machine-plane-s-passkeys-approve.md)).
An agent has no passkey, so it never approves those. Adding or removing a
passkey takes another of yours
([Page-only actions](#page-only-actions-need-a-browser-and-a-passkey)).

The sections below that describe device certificates, rosters signed by
devices, recovery codes and approving a device are the design as it was:
what older records in control's tables still mean. The functions they
name that checked a device's signature (`Trust::evaluate`,
`Roster::follows`, `team::raise_ok`, `hosted::accept`, the `checkpoint`
module and the like) went in #2334.

## Summary

Of the device-key design; for what holds for every machine now, see
[What control can do to your machines](#what-control-can-do-to-your-machines).

- **One channel type:** every client–daemon stream through control, or
  from one machine to another, is a Noise channel,
  `Noise_IK_25519_AESGCM_SHA256`, on the relay *and* on direct paths.
  Browsers run it on WebCrypto alone; daemons and the CLI use `snow`. The
  one exception is a daemon's own page (`http://127.0.0.1:7681`, or its
  tailnet name): it talks to the daemon it came from over plain `/ws` and
  its API, under the same access checks, and control isn't in that path.
- **Every viewer gets its own channel, including on shared sessions.**
  Sessions have no shared key. Revoking someone closes their channel; there
  is no key to rotate. Giving or taking away owner (a team owner made a viewer)
  closes it too, and their client opens a new one in the new role; a change
  between editor and viewer takes effect on the open channel. What a
  channel was streaming (a follow) ends with it, and a follow over any path
  ends once its reader may no longer read that pane. Fanning out one ciphertext at the relay waits until
  a measured need (see [Fan-out](#fan-out-later-if-ever)).
- **Device keys:**
  - a browser keeps a non-extractable X25519 key (for Noise) and an Ed25519
    key (for signing approvals) in IndexedDB;
  - the CLI and daemons keep key files;
  - a passkey's PRF output re-derives a browser's keys after storage is
    lost, and a synced passkey is one device everywhere it syncs (see
    [PRF](#prf-re-deriving-a-browsers-keys)).
- **Trust:**
  - control distributes keys, but each device certificate is signed by a
    device the account already trusts;
  - daemons verify the chain themselves, so control can't add a reader;
  - a joining machine pins its account's root only once the device that
    approved it has answered a secret in the machine's approval link,
    which control never sees ([Joining](#joining-a-machine-the-secret-in-its-link));
  - a new browser, phone or app window does the same with the code it
    shows, scanned or typed on a device you already use
    ([Approving a new device](#approving-a-new-browser-or-phone-the-code-it-shows)).
- **Relay:** control keeps each enrolled daemon's relay socket (the daemon's
  mux, `relay_ws.rs`) and splices clients onto it. It keeps connection
  metadata and byte counts. With machine tokens it can read what it splices
  (see above).
- **Read-only links:** a link carries a one-off key in its fragment
  (`#link=…`), the channel's static key. The daemon lists that key as a viewer of one session until the
  link expires.
- **Push:**
  - the daemon encrypts the notification (RFC 8291) to a subscription
    the device signed, or, since machines trust control (aru-141), to one
    control vouches for;
  - control only adds the VAPID signature and posts it (or, for the
    iPhone app, puts it in an APNs notification);
  - control's own notices (something waits for approval, someone came in
    on an invite, a reset) it encrypts itself, and they say what happened;
  - chat's pushes (M122) are control's own too: who, where, and the
    first 200 characters of the message.
- **Chat:** held by control in plain text (M122): channels, DMs and the
  threads about panes, with the lines people choose to quote from a pane.
  The rest of a pane never reaches control.

## Keys

| Holder | Keys | Where | Lost when |
|---|---|---|---|
| Browser / PWA | X25519 `noise`, Ed25519 `sign` | IndexedDB, non-extractable `CryptoKey`s (wrapped where those don't survive: below) | site data is cleared; Safari's 7-day eviction for sites not added to the home screen |
| CLI, before #1007 (none makes one now) | X25519 + Ed25519 | `~/.config/arugula/cli-key`, 0600 | the file is deleted (`arugula login` and `arugula logout` remove it) |
| Daemon | X25519 `noise`, Ed25519 `sign` | `<state>/daemon.key`, 0600 | the state directory is deleted (re-enroll) |
| Recovery code | Ed25519 seed | printed once at first sign-in, never stored | the user loses the paper |

The spike checked in Chrome 153 (desktop, headless) that:

- both key types generate as non-extractable (an export attempt throws);
- they survive a reload from IndexedDB;
- they work with `deriveBits` and `sign`.

Safari and Firefox support both curves (Safari 17+, Firefox 130+). The
phone runs below confirm Safari on iOS.

**WebKit loses X25519 keys in IndexedDB.** Playwright's WebKit
(Safari 26.6's engine, on Linux) stores a record holding an X25519
`CryptoKey` and reads it back as `null`, in the same page load or the next;
Ed25519 and AES-GCM keys come back fine. A Safari that enrolled therefore
made new keys on every later page load, and its approvals were signed by a
device nobody trusted. Now:

- **Keys are checked after they're stored:** read back from IndexedDB, they
  must sign what their public key verifies and agree on an X25519 secret,
  before the browser enrolls. The same check runs on every load.
- **Where the check fails, the keys are kept wrapped:** generated
  extractable, then stored as PKCS#8 encrypted with a non-extractable
  AES-GCM key (`wrapKey`), and unwrapped inside WebCrypto as
  non-extractable on each load. If that fails too, the page says this
  browser can't keep a device key.
- **What wrapping gives up:** script running in the page's origin (an XSS,
  a malicious build) can unwrap the keys as extractable and copy them out,
  to use anywhere until the device is removed. With plain non-extractable
  keys it can only use them while it runs in the page. On disk both forms
  are equally readable to someone with the browser profile.
- **A browser enrolled with keys it lost** forgets its place at boot and
  works on with machine tokens (#1004); before, it said so and offered to
  enroll again.
- `/key-probe.html` (on control and on every daemon) runs the round trip
  in whatever browser opens it and says plainly whether it works, with the
  Safari version.

**A device certificate** is what control stores and hands out:

```
{ v: 1, account, device: <id>, kind: browser|cli|daemon|recovery|app, name,
  noise: <x25519 pub>, sign: <ed25519 pub>, created, approver: <device id> }
  + sig: Ed25519(approver.sign, `illogical device v1` and each field above, a line each)
```

- The **first device** of an account is self-signed. It is trusted on
  first use, like an SSH host key.
- Every later device, daemon or recovery code is signed by an existing
  device. That is the *New device?* prompt. Daemons and pages judge the
  approver as of the certificate's `created`, so the approving page dates
  it as it signs. Control stores a new certificate only when its approver
  is a device the account trusts now and its `created` is within ten
  minutes of control's clock (`approval_ok`), on every path: a presigned
  enrollment, an approval, a machine's or the CLI's join, recovery codes.
- Daemons and pages don't take `created` alone: each stamps every
  certificate and revocation with the round of looking it first saw it
  in (`arugula_e2e::checkpoint::drop_late`; rounds are counted in
  `control.json` on a daemon and in the browser's storage on a page, not
  read off a clock). A certificate first seen in a later round than the
  revocation of the device that approved it doesn't count, whatever
  `created` says. So once a machine or page has seen a device's removal,
  that device's key can't approve anything new there by dating it
  earlier. What a device approved before its removal arrives with the
  removal or before it, and stays. This holds only where the removal was
  seen first: a machine or page that receives a backdated certificate
  together with the removal, or before it, judges it by `created`. What
  was held before stamps were kept is let off once; a certificate first
  supplied after that is judged like any.
- Daemons and pages read only certificates signed by the key of the
  device they name as approver; any other is set aside before anything
  else, so it can't count against one that is. Since #761 a new browser is
  approved with the code it shows rather than a fingerprint to compare
  (the first 8 bytes of SHA-256 of `"illogical device id"‖noise‖sign`, which a page from before
  codes still shows).
- **Who signs what** (`Kind::certifies`, the page's `certifies`): a
  browser signs any kind. A recovery code signs people's devices, not
  machines. A CLI signs CLIs and machines, and the desktop app (`app`)
  signs apps, CLIs and machines: their keys sit where a program on their
  computer can read them, so neither makes a browser, nor a recovery code
  (which would make one). The app is never an account's first device.
  Daemons and pages drop a certificate that breaks this, wherever it is in
  the chain.
- **What only a browser all the way back does** (`Trust::browser_chained`:
  the device is `browser`, and every device that certified it, the root
  included, is `browser` or a recovery code): remove a browser, a phone or a recovery code. A team's
  editor or owner (a roster, a presigned or Ask me first invite), and any
  roster version that changes who the owners are (removing, demoting or
  moving one too), comes from that or the desktop app's device, never a
  CLI (`team::raise_ok`; Jake, 2026-10-22, and for owners 2026-10-31:
  an agent can read a CLI's key, and a roster a machine takes stays taken
  after the key is revoked). Daemons and pages ignore such a paper from
  anything else. A CLI or the app still adds viewers, removes machines,
  CLIs and apps, and moves machines.
- **A team's owners change with a passkey too** (DK7, #388, aru-126). A
  browser or the app of an owner signs a roster version that makes or
  removes an owner (or moves an owner's entry to another root), and its
  machines check that signature, as for any version. Control takes
  such a version (`Roster::changes_owners`) only with a user-verified
  passkey assertion over its bytes (`Roster::owner_challenge`) from the
  signed-in account, an owner of the version before, checked against that
  account's passkey log for control's own sites (`OwnerProof::checks`). It
  keeps the proof beside the version and hands it out with the rosters
  (`owner_proofs`), so anyone can check it. Versions from before carry
  none and count as they are. A machine from before this (no
  `owner-passkeys` feature) takes an owner only from a browser all the way
  back, so control holds an owner the app made until every
  machine checking the team says it understands one.
- The app's devices from before it had a kind are `browser` certificates
  it named ("Arugula app on …"). Control holds them to `Cert::is_browser`
  on every link, the root included: they, and browsers they certified,
  make no new browsers, recovery codes, owners or editors, and remove no
  browsers. What they did before stands. The deploy approval (M218) asked
  the same of every link until DK4 (aru-126): it's a passkey's assertion
  alone now, whatever devices the owner has.
- A daemon's own certificate is signed by the device that approved its
  `join` code. When the approver puts it in a team, that device also
  signs the choice (`illogical team join v1`: the daemon, the team, its
  founder). The daemon pins only a team signed that way, or named in a
  signed move (`illogical machine move v1`) from one of its account's
  devices or, taking it out, an owner of its team. Since aru-141 (#1004)
  it also takes a move on control's word (`Move::on_controls_word`: no
  signer, no signature), which a person with no device key makes on
  control's page: control takes one only from the machine's own account
  or, taking it out, an owner of its team, and only for a machine that
  says it understands it (`controls-moves`).
- A machine is its team's only while its account is in the team. The
  version that leaves that account out takes its machines out of the team
  at control, in the same write (`drop_departed_machines` in
  `crates/control/src/db.rs`), with no move to sign: control serves it no
  newer roster, nobody's certificates and no member's push subscriptions,
  routes no member to it, and the platform hears it moved. The machine
  keeps the last roster it checked; asking for more, it's answered with
  none.
- **A team's member list** (its roster) is versioned, and each version is
  signed by a device of an owner in the version before, or is control's
  word since #1005 ([above](#what-control-can-do-to-your-machines)). The
  one exception is a **presigned invite**:
  - The owner's device signs `illogical team invite v1` (team, role,
    expiry, a one-time Ed25519 public key) when it makes the link. The
    private half of that key goes only in the link's `#fragment`
    (`#pinvite=<team>.<seed>`). Signing in with GitHub from the link keeps
    the seed in the tab's `sessionStorage` rather than in the `next` URL
    control sees, and pages from before presigned invites don't recognize
    the fragment, so they never send the seed as an invite code.
  - The invitee's device writes the next version (`v: 2`). It is the
    previous version plus the invitee at the end, with the invite listed
    as `spent`. The one-time key signs `illogical team redeem v1` over
    that exact member and version, and signs the whole roster too (`by` is
    the one-time key). No device of the invitee's signs it: devices are
    judged as of now, so revoking that device later would stop every later
    version from checking.
  - Daemons, control and browsers accept it only when all of these hold:
    the invite is signed by a device of an owner in the previous version;
    it isn't for an owner; it's unexpired at the version's `at`, and that
    `at` isn't before the previous version's; it isn't already spent; and
    nothing else changed.
  - Control sees the proof only when the invitee submits it. Because the
    proof names that account and root, control can't move it to an
    account of its own.
  - **Accepted risks:**
    - The link is a bearer token. Whoever holds it joins, which is why it
      lasts a day (control refuses longer, past ten minutes for the owner's
      clock), works once and never grants
      owner.
    - Expiry is checked against `at`, which the invitee writes. Control
      also refuses an expired invite by its own clock, but a daemon can't
      tell.
  - **Older daemons** refuse `v: 2`, and would then stop taking any later
    version of that team's roster, removals included. So every daemon
    tells control what it understands on each team call
    (`features=presigned-invites`), and control makes a presigned invite
    only when every daemon that checks the team's rosters has said so. That
    means the team's own machines, plus any machine that asked about the
    team in the last week because a session was shared with it. Otherwise
    the owner gets an *Ask me first* link and a note naming the machines to
    update. Control checks again when the invite is redeemed, since a
    machine may have started checking the team in between.
  - Once a team's history has a `v: 2` version, an older daemon can't
    follow it. Control won't put one into such a team (a join or *Move
    to…*; daemons also report their features when they ask to join and on
    every trust refresh). A daemon that was only shared a session with the
    team gets nothing for the team until it's updated: its members lose
    that session there, rather than members who were removed keeping it.
- **Rosters only move forward** (`control::newer_roster`):
  - Every machine that holds a team's roster (the team's own machines,
    a machine a session was shared with, a hosted machine of a team's
    project) keeps the last version it took in `control.json`. Since
    #2334 it takes control's word for it: the newest well-formed version
    of that team control sends, when it's newer than the one held, signed
    by a device or by nobody, with versions left out or not; a first look
    takes the newest directly. An older version, or another version with
    the same number, is ignored, and the machine keeps what it had. A team
    control stops answering for keeps its last roster too, but nobody
    gets in through it until control answers for it again. (Before #2334
    a machine walked the signed history from version 1, checking each
    version a device signed against its signer's certificates
    (`arugula_e2e::checkpoint::advance`).)
  - An owner's page does the same in the browser (`team-rosters.ts`): it
    keeps the last roster it checked for each team, checks control's
    latest against it (fetching the versions in between), and signs a
    change only on top of a version that follows. If control's latest
    doesn't follow, the page shows control's all the same (#1005) and
    changes it on control's word, unsigned. The page keeps what it checked in
    memory for as long as it's open. Certificates, removals and locks are
    kept as one store per browser, and each look at them is one
    transaction under a browser-wide lock (the Web Locks API): it reads the
    store afresh, counts its round after the stored one and writes back
    before another tab may look, so tabs never share a round or split a
    removal from the certificate it rests on. What a look needs from
    control is fetched before it takes the lock, each fetch given up after
    15 seconds, so a slow answer doesn't hold up other tabs. If the browser has no such
    lock, can't read or store what it checked, or finds it gone after this
    browser kept it, the page keeps nothing from that look: it goes on with
    what it held before (control's answer only on a first look), signs no
    team change, and lists no one else's machines.
  - The first time a page sees a team, it checks the whole signed history
    from version 1, which the founder it pinned signs. A version before
    the latest may have been signed by a device removed since: the page
    takes it if that device counted as of the version's date and the page
    hadn't seen its removal before this look, and says so in Teams. The
    latest version must be signed by a device that counts now. Every
    version is checked with the certificates the page holds for its
    owners, the ones it fetched for history included. Machines check no
    signatures since #2334: they take control's newest version.
  - When a member's root changes between the version the page held and
    the one it takes, Teams shows the old and new fingerprints until you
    dismiss them, so you can check another key for that account with them.
- An ***Ask me first* invite** carries a one-time key too (#762), so
  admitting someone needs no fingerprint:
  - The owner's device signs `arugula team ask invite v1` (team, role,
    when it was made, expiry, a one-time Ed25519 public key). Its own
    domain, so it can never be taken for a presigned invite. The private
    half goes only in the link's fragment (`#askinvite=<team>.<seed>`),
    kept off control at sign-in as a presigned seed is. Control names the
    invite by the public key.
  - Whoever uses the link signs `arugula team ask v1` (team, their account,
    their root, the key) with the one-time key, and control stores that
    proof with the request. It refuses a request without one, but that's
    only a courtesy: the owner's page checks the invite is signed by a
    device of one of the team's owners and the proof names that account
    and root, and shows nothing else. So control can't put an account of
    its own (or move someone's proof to one) in front of an owner.
  - The prompt says who used the link, when the link was made and for
    which role, all from what the owner's device signed. *Add them* signs
    a plain `v: 1` roster with that role and root (`v: 2` while it, or the
    version before, lists a spent presigned invite that hasn't expired), so
    older daemons follow it and no feature gate is needed.
  - **Accepted risk:** as with a presigned link, it's a bearer token for
    asking: anyone who has the link can ask, for a week. The owner still
    says yes to each, by name.
  - Links and pending requests from before #762 were dropped when control
    updated (`#invite=<team>.<code>` now says to ask for a new link).
- An **invite to a person** (Arugula #1830) names someone, not a link's
  holder: an owner types a GitHub login or an email address, and the
  person sees the invite in the app (Settings, and Needs you) and joins in
  one click. It's on control's word, like the rest (#1005):
  - Nothing is secret and no device signs it. Control keeps the team, the
    role (editor or viewer), the account the login or address matched when
    it was made, or else the login or the address alone, who made it, and
    its expiry (a week). Only the team's owners and the person it names see
    it.
  - A login or address with no account yet matches whoever later signs in
    with that GitHub login, or whose verified address it is (GitHub's
    primary verified address, or one verified by its link), when the
    invite is read: nothing is copied at sign-up.
  - *Join* checks again that the account signed in is the one it names,
    then control writes the team's next version adding them, unsigned, as
    an owner admitting a request does, so machines take it with no new
    feature. A lock, a revoke or a decline drops it.
  - **Accepted risk:** control decides whom it names. A control that lied
    could add an account of its own this way, which it already can on its
    word (#1005); an owner sees every new member in the roster, and their
    push says who joined.

**Verification on the daemon:**

- The daemon keeps its account's chain (the certificates back to the
  first device) and caches it on disk, with every revocation it has seen,
  its team members' and the people it shares with too.
- A client's Noise static key must belong to a certificate that chains to
  that root, isn't revoked, and has a role on the session it touches
  (the multiplayer principals; role grants are signed the same way).
- Control serves the chain, but it can't extend it: it holds no `sign`
  private key.

**Revocation:**

- A revocation is `{v, account, device, at, by, sig}`, signed under
  `illogical revoke v1` by a device of the account (not a machine), and
  control refuses one dated more than ten minutes from its clock. A team's
  member is removed by a new roster version instead.
- A browser, a phone or a recovery code is removed only by a browser all
  the way back to the root. Daemons and pages ask that of the signer's
  certificates that count (`Trust::evaluate`): another certificate for a
  device on that chain neither stands in for one that counts nor sets it
  aside.
- Removing a device signs out control's sessions that are that device's,
  and the platform page's sessions they made.
- Control distributes revocations to daemons as it does certificates.
  Devices don't send them to daemons themselves: a daemon learns of a
  revocation on its next refresh from control.
- **Revocations only add up** (`arugula_e2e::checkpoint::refresh_account`):
  a daemon keeps every revocation it has seen, for its own account, its
  team's members and the people it shares with, and a later answer from
  control can't take one away. A member's removals outlive their
  membership: if they're let back into the team, those still count. An
  owner's page keeps its own account's removals, its teams' members' and
  those of people whose machines it lists the same way, in the browser.
  A device a daemon holds as removed (and
  what that device approved after) can't count again: if control's
  certificates would let it back in, for instance by leaving out the
  certificate a revocation rests on, the daemon keeps the certificates
  it had. If `control.json` can't be written, what a refresh found still
  counts in memory, and every refresh tries to save it again until it
  can. (Machines stopped keeping certificates and removals as no device
  got in: their own account's and people's with #2308, teams' members'
  with #2334.)
- **Accepted risk:** a malicious control can *withhold* a revocation from a
  daemon that hasn't seen it yet. Control can't add readers, but it can
  delay removing one. As with Tailnet Lock, this is written down rather
  than solved.
- **A team's lock is signed** (`arugula team lock v1`: team, locked or
  not, the roster version, when, and the signing device). An owner's page
  signs it, control keeps the latest and hands it out with the plain
  `locked` older machines read, and refuses one an owner didn't sign.
  A machine takes a lock record only if a device of an owner in the roster
  it holds signed it, against a version it has, and it's newer than the
  record it holds (`arugula_e2e::checkpoint::take_lock`); a team's hosted
  machines hold it too. Without one the team stays as the machine holds
  it: control's plain word can lock a team (it can refuse service anyway),
  never unlock it. Control writes a lock only if it's newer than the one
  it holds, checked as it writes, and refuses one dated more than ten
  minutes ahead of its clock. Since #1005 a machine and the page go by
  control's plain `locked` instead, which an owner sets on control's page
  with no signature; a signed lock is kept for the record, and since #2334
  a machine neither keeps nor checks one.

**Recovery** (gone from the page since #1004: none are made, shown or
taken; certificates of kind `recovery` made before still chain):

- At first sign-in, the user gets two recovery codes. Each is an Ed25519
  seed, shown as 52 letters and digits in fours, whose certificate (`kind: recovery`) the first
  device signs.
- A browser or a phone of the account, one all the way back to the root,
  can make new ones. It signs their
  certificates and revokes every code still good, in one request; control
  refuses new codes that don't retire the old.
- A recovery code lets in exactly one device.
  Control records which, once, when it first takes an approval by the
  code (`recovery_uses`), and refuses any other device by that code on
  every path from then on (`recovery_spent`). It serves an account's
  certificates in the order it approved them, and daemons and pages count
  only the first device a code signed in that order, whatever time a
  later certificate claims. The page that used it also revokes it.
- Control never sees the seed.

### PRF: re-deriving a browser's keys

Gone from the page since #1004: signing in with a passkey asks for no PRF
output and takes no keys, and *Use on new computers* is gone. A browser that
took a passkey's keys before keeps them as the device it was.

A passkey created with the `prf` extension returns 32 bytes per salt, the
same every time for that credential. Since #764 those bytes are the
browser's device keys, where the passkey gives them:

- **Derivation** (`adoptPrfKeys` in `web/src/shell/e2e/keys.ts`): every passkey
  ceremony (making one, signing in) asks for PRF at two fixed salts,
  `"arugula device noise v1"` and `"arugula device sign v1"`. Each output
  goes through HKDF-SHA256 (no salt, `info` `"arugula device x25519 v1"` or
  `"arugula device ed25519 v1"`) to a 32-byte seed, imported as PKCS#8
  (X25519 and Ed25519). The public halves come from exporting a private
  JWK once; the keys are then stored non-extractable, as `adoptKeys` stores
  any (wrapped where WebKit needs it). The salts and `info` strings are
  frozen: changing one makes every passkey a new device.
- **Recorded per passkey:** the page tells control whether the passkey
  gave PRF (`enabled` when it's made, output at sign-in), kept in
  `passkeys.prf` and listed in `/api/me/passkeys`. Control never sees the
  output.
- **Which browsers take the keys:** a passkey sign-in on a browser that
  isn't a working device of that account (new, site data cleared, keys
  lost). One that is keeps its own keys. A browser waiting for approval
  offers *Use your passkey*, which signs in again and takes them.
- **The first time**, the passkey's keys are a new device, named for what
  keeps the passkey when control knows it from the AAGUID ("iCloud
  Keychain passkey", else "Passkey"). It's approved once like any other
  browser (with its code), unless the authenticator gave PRF as the
  passkey was made, at sign-up: then it's the account's first device.
- **Or a browser adds it first** (#641). A browser that's already a
  working device keeps its own keys when it adds a passkey, so it's offered
  the passkey's device too (*Use on new computers*, under Sign-in and
  account for a passkey added earlier). One more passkey prompt gives the
  PRF output, on a challenge of the page's own that goes nowhere; the
  browser derives the keys in memory, signs the device's certificate
  (`passkey_device` on `POST /api/devices`, which leaves its own sign-in
  alone and refuses rather than queues), has the device sign the root it
  pinned, and forgets them. It's a browser approving a browser, under the
  same rules (`approval_ok`, `Kind::certifies`), so a CLI or the app can't.
  The next browser with that passkey goes straight to *Every later time*,
  and a new computer needs no other device. `passkeys.device` says which
  device a passkey is, as a browser said, for the page's words only: a
  valid pin can be sent with any of the account's passkeys, so nothing
  trusts it. Removing a passkey doesn't remove its device, which keeps
  reaching machines until it's removed under Devices; the dialog says so.
- **The pin.** Once approved, that device signs
  `arugula device pin v1`, the account and the root it pinned
  (`devicePinBody`, `arugula_e2e::cert::device_pin_body`), and control keeps
  it (`POST /api/devices/{id}/pin`, checked against the device's key).
- **Every later time** (storage cleared, another browser the passkey syncs
  to) the browser derives the same keys, finds the device in the account,
  and checks the pin with its own key before it takes the root (a device
  that is the account's root needs no pin: it's its own root). Control
  can't make that signature, so it can't hand the browser an account of
  its own, which is what the code does for a browser approved normally
  (below). No approval, no new certificate.
- **A device that was removed, or whose pin is missing or doesn't check
  out,** gives way: the browser drops the passkey's keys, makes its own and
  asks to be approved, as before. Revoked keys never come back, so once the
  passkey's device is removed, that passkey only signs in.
- Where PRF isn't available, losing storage means a new device key and an
  approval from another device. That is safe, just less convenient. **So
  PRF is an improvement, not a requirement:** control's accounts ship either
  way, and nothing changes for a passkey without it.

**The trade-off: a synced passkey is one device.** iCloud Keychain and
Google Password Manager sync the credential, so every device sharing it
derives the same keys and is that device: whoever holds the passkey (or the
account it syncs through) reaches your machines without an approval.
That's the trust the passkey already carries as a login, now carried to the
machines too. Removing the device removes it on all of them at once; a
passkey you don't want to stand for a device is one to remove from the
account.

**Go/no-go per platform:**

| Platform | `extension:prf` | Same device after clearing site data | New computer, same synced passkey | Verdict |
|---|---|---|---|---|
| Chrome, Linux | not yet checked | not yet checked | not yet checked | not yet checked |
| Chrome, Mac | not yet checked | not yet checked | not yet checked | not yet checked |
| Safari, Mac (iCloud Keychain) | not yet checked | not yet checked | not yet checked | not yet checked |
| Safari, iOS | not yet checked | not yet checked | not yet checked | not yet checked |
| Chrome, Android | not yet checked | not yet checked | not yet checked | not yet checked |

The spike saw Chrome 153 (Linux, headless) report `true`.
`passkey.spec.ts` runs the round trip on Chromium's virtual authenticator
(`hasPrf`), which says nothing about real ones.

### Joining a machine: the secret in its link

The chain a daemon checks is only as good as the root it pins, and at
`join` that root comes from control. A control that wanted to read a
machine could approve it itself, into an account of its own (its own
"first device", signing the daemon's certificate), and every check above
would pass. So the daemon doesn't take the root on control's word. Since
#760 nothing is compared for it; the person carries a secret instead:

- **The code has two halves.** Control gives the machine its code (the
  lookup: ten characters derived from the machine's keys, which control
  sees, as before). The machine makes a secret of its own, 16 characters
  of the same alphabet (80 bits), and prints the approval link as
  `#join=<code>.<secret>`. The fragment never reaches control's server.
  Typed, it's one code, `XXXXX-XXXXX.XXXX-XXXX-XXXX-XXXX`; the page splits
  it and sends control only the code. Signing in with GitHub on the way
  keeps the whole link in the tab's sessionStorage and gives control only
  `#join=<code>` to come back to, as a presigned invite's seed is kept.
- **The code commits to the machine's key.** The approving page recomputes
  it from the certificate control shows, so control can't swap in a key of
  its own; the link brings the code from the machine, so nobody compares
  it by eye.
- **The approver binds its answer to the secret.** With the certificate it
  signs, the approving device sends
  `HMAC-SHA256(secret, "arugula join secret v1", account, root, the machine's device id and keys)`
  (`arugula_e2e::cert::join_mac`), where the root is the one that device
  pinned when it enrolled, not control's word now. Control passes it on to
  the machine as it is (`mac` in the approval and in the machine's poll).
- **The machine checks it** against the account control says it's in and
  its own keys, and pins that root without asking anyone: `arugulad join`
  and `arugula login` finish on their own, and Getting started goes from
  the code to joined. Control can't make that MAC for a root of its own,
  or for a key of its own, without the secret.
- **One guess per code.** A wrong MAC ends the join: the daemon asks
  control to drop it (best effort) and removes its key, so the next join
  has a new key, a new code and a new secret. The CLI never saved its key.
  A mistyped secret ends up here too.
- **Offline guessing.** Control sees the MAC, so it could try secrets
  against it offline and then answer for an account of its own. That's
  why the secret is 80 bits rather than the code's 50: out of reach while
  the join lasts (ten minutes). A shorter typed code would need a PAKE
  (CPace or SPAKE2) over it instead of a plain MAC.
- **Without the secret.** A page that has only the code (typed alone, or
  brought by a browser that came to approve the machine, #326) asks for
  the whole code before it offers Approve. An approval that reaches a
  machine with a secret but no MAC is refused unless `--account
  FINGERPRINT` names the account (scripts that pass it keep working), or
  it's a machine going back into the account it was removed from, by the
  root it kept itself. Getting started no longer refuses it (#1003): it
  saves whatever control approves, as it saves a one-click Add (aru-141).
  `arugulad join` and `arugula login` still check.
- **A one-click Add answers the secret too** (aru-141, with a control whose
  `/control.json` says `join_secret: 2`). A page with no device key adds a
  machine with no certificate, and with it sends
  `HMAC-SHA256(secret, "arugula one-click join v1", account, the machine's device id and keys)`
  (`arugula_e2e::cert::one_click_mac`), over the account's id, since such
  an account may have no root. Control refuses an Add with no MAC for a
  machine that made a secret, telling the person to open the link the
  machine printed, and passes the MAC on in the machine's poll. The
  machine checks it against the account control says added it before it
  saves anything; a missing or wrong one ends the join and drops the key,
  as above. So adding a machine takes the whole link (or the whole code
  typed in), not the code alone. With an older control the machine takes a
  one-click Add as before. `--account FINGERPRINT` holds for a one-click
  Add as well: the account must be that one, by its id or its root
  device's, or the machine refuses it and stays unjoined. A join token
  (`arugulad join --token`) is already bound to its account and needs
  neither.
- **Turning it down takes the code alone.** Cancel on the page
  (`POST /api/joins/{code}/reject`) stops the machine waiting, and anyone
  signed in who has the code may send it, as they may look the join up;
  it's rate-limited as approving is. A limit for now: someone who has seen
  a code can end that join once, and the machine asks again with a new
  code and secret. Binding a cancel to the secret would need the machine
  to check it, as it checks an approval's MAC.
- **What this rests on:** the machine's side is the daemon's own output
  (terminal, or its local page), which control doesn't serve. The other
  side is the approving device, and it's only as trustworthy as that
  device's own pin (below) and the client code it's running
  ([What holds against control](#what-holds-against-control)).
- **Older daemons and CLIs** don't say `join-secret` when they ask to join
  (`features`, as `presigned-invites` is said), print no secret, and get no
  MAC. The page shows them the old way: the code to check against the
  machine's, and the account's fingerprint (its root device's id, the first
  8 bytes of SHA-256 over `illogical device id` and its keys, as
  `1a2b-3c4d-5e6f-7a8b`), which the
  machine then shows and asks about (`y`, or the fingerprint typed;
  `--account FINGERPRINT` without asking; Getting started saves it without
  asking since #1003). A newer daemon or CLI does the same with a control that
  doesn't say `join_secret` in `/control.json`, so a control that lies
  about that gets the compare, not a pass. Daemons from 0.16.0 and before
  pinned without a check; control now refuses them (426), saying to update.
- **Trust on first use, still:**
  - an account's first device is self-signed, and trusted on first use.
    Control says who's first: a browser told that its account has no
    device yet makes itself the root, checking only that control names no
    other, which is how an account starts. So a control that says an
    account has no device can have a browser become its first root,
    even for an account that has devices elsewhere: a sign-up and that
    lie read the same to the browser. A browser enrolling as a
    later device no longer takes the account's root on control's word: the
    device that approves it answers the code it shows
    ([below](#approving-a-new-browser-or-phone-the-code-it-shows)), and the
    desktop app signed in from a device takes that device's root
    ([below](#signing-in-the-desktop-app-one-allow)). What's left: a
    browser let in by a recovery code takes the root control names (the
    recovery certificate must chain to it, but control picks the chain)
    and compares no fingerprint: a limit for now, and a step that shows
    the account's fingerprint to check comes after launch; and one
    approved by a page from before codes shows the account's
    fingerprint to compare;
  - a machine joined before 0.17.0 pinned whatever root control sent then.
    Its *Devices and machines…* fingerprint and `control.json`'s
    `trust.root` should be the same; if not, `arugulad leave` and join
    again.
- **Hosted machines** (step 5) join under a project's delegation instead
  ([below](#hosted-machines-a-projects-delegation)).

### Approving a new browser or phone: the code it shows

Gone since #1004: no page waits to be approved, so none shows a code, and
`#device=` links lead nowhere. Control still takes the requests an older
page makes.

The same mechanism as a machine's join (#761). A browser, phone or the
app's window that waits to be approved shows a code instead of its
fingerprint:

- **The code** is `<lookup>.<secret>`, as text and as a QR code of the
  link `#device=<lookup>.<secret>` on control's page. The lookup is its
  keys' code (`joinCode`, ten characters); the secret is 16 more of the
  same alphabet (80 bits), made by the waiting page and kept in its
  `localStorage` with its key id, so a reload shows the same code. The
  secret never reaches control: the waiting page sends only its
  certificate and `features: "device-secret"` with its request, and
  signing in with GitHub from a `#device=` link keeps the link in
  sessionStorage rather than in `next`.
- **The approving device** reads it: a phone's camera opens the link,
  *Scan it* reads it in the page (`BarcodeDetector`, or jsQR where there's
  none), or the rest of it is typed into *New device?* after the lookup,
  which the page shows fixed (the request's keys give it). The lookup
  must be that request's keys' code, so control can't swap the key, and
  sends with the certificate it signs
  `HMAC-SHA256(secret, "arugula device secret v1", account, root, the device's id and keys)`
  (`deviceMac` in `web/src/shell/e2e/cert.ts`), where the root is the one the
  approving device pinned. Control keeps it with the device (`mac`) and
  hands it over with the approval (`GET /api/devices/{id}`).
- **The new device checks it** against the account and root control names
  and its own keys before it pins that root. Control can't make that MAC
  for a root of its own without the secret. A wrong one is refused, and
  the secret is dropped (one guess per code): the browser says to enroll
  again. Offline guessing against the MAC is out of reach for the same
  reason as the join's.
- **A browser that came to approve a machine** (#326) adds its code to the
  link it hands on (`#join=<code>.<secret>&device=<lookup>.<secret>`), so
  the device that approves the machine approves it along with the
  machine's MAC; without the link, its card asks for its code.
- **Older pages:** a page from before codes (a tab left open across a
  deploy) still lists the request with its fingerprint and approves it
  without a MAC; the waiting page has the fingerprint a click away. The
  new browser then doesn't pin the root silently: it shows the account's
  fingerprint and asks the person to check it on the approving device
  (*It matches*, or forget this browser). A waiting page from before
  codes says no `device-secret`, and the approving page shows its
  fingerprint to compare, as before. Control says `device_secret` in
  `/control.json`; without it the waiting page shows its fingerprint.
- **Not covered:** a recovery code approves a browser by itself, with no
  other device to answer a code.

### Signing in the desktop app: one Allow

Since #1004 Allow sends no certificate, and the app's window doesn't take
the keys an older page signed for it: it reaches machines with tokens, as
any new browser does. Since #1007 the app's sign-in page makes no keys at
all. What follows is how it made the window a device before.

The desktop app's window signs in through the person's browser
(`crates/control/src/app_login.rs`), and since #758 nothing is compared:

- **No code.** The browser hands the one-time grant to
  `http://127.0.0.1:<port>`, the app's loopback port on the computer the
  browser runs on, and redeeming it takes the verifier only the app holds
  (PKCE). A link someone else started can't sign their app in as you: their
  app isn't listening on your computer. The page still warns when the app
  asked from another network than the browser's.
- **Allow makes the app a device, an `app` one.** The app's own sign-in
  page (served by the app, not control) makes the window's device keys and
  sends their public half with the ask. Control shows them to the browser,
  and a browser that's one of the account's devices signs an `app`
  certificate for them when the person presses Allow. The certificate and the root that browser
  pinned go with the grant to the loopback port, never through control.
  The app hands the keys (PKCS#8, in the redeem link's fragment) and the
  certificate to control's page in its window, which takes the keys as its
  own, checks the certificate is for them, enrolls with it (control accepts
  a certificate already signed by a trusted device), and pins the root the
  browser had rather than control's word for it.
- **If control lied about the keys,** the browser signed keys the app
  doesn't hold, and only the app saw that certificate: the window finds it
  isn't for its keys, and asks to be approved like any new browser. Control
  gets nothing it can use.
- **Falls back to an approval** when there's no certificate: the app
  couldn't make keys (a webview without WebCrypto's X25519 or Ed25519), or
  the browser couldn't sign. The window then makes its own keys and waits
  for a device to approve it, with the code it shows, as a browser does.
- **What this rests on:** control's page in the browser, which signs, and
  in the app's window, which takes the keys: the same page the
  [last row below](#what-holds-against-control) already trusts. The
  private keys leave WebCrypto once, from the app's sign-in page to the
  window's, through the app (in memory) and a URL fragment the page clears
  at once; they're stored as any browser's are from then on.
- **Why `app`, not `browser`:** the grant and the certificate go to
  whatever listens on `127.0.0.1:<port>`, which on that computer could be
  another program, an agent's included. So the window's device reaches the
  account's machines and approves machines, CLIs and other apps, but never
  a browser, a phone, recovery codes or a deploy. The prompt says so. A
  session the hand-over made (`sessions.via = app`) enrolls an `app`
  device only. Daemons and CLIs from before `app` can't read one, so
  control leaves `app` certificates out of what it answers a client that
  neither sends `x-arugula-features: app-devices` nor has a cookie, as a
  page does (`compat.rs`): such a
  daemon doesn't let the app's window in until it's updated.
- **A limit: anything on that computer can ask.** Since #1004 the window
  is a page's session (`sessions.via = app`), not a device. A program
  running as the person can start the app's sign-in, take the grant at its
  own loopback port and redeem it as the app does, and its session is the
  window's, not a CLI's. It takes the person's Allow, so the prompt says
  that it's a program on this computer that says it's the app, and that it
  gets what the page has. Binding the grant to the signed app would close
  it, and is left for later.
- **Older apps and controls:** an app from before #758 sends no keys and
  no `features: ["no-code"]`, so control gives it a code and the page shows
  it, as before. A newer app on an older control gets a code back and shows
  it; that control's page never signs, so the window asks to be approved.

### Sharing with a person: their key on first use

Since #2309 a share goes on control's word: the page pins no one's root,
warns of no key change and verifies no one. What follows is how it did
before.

Sharing a session with someone found by their login (#763) is Signal's
model: control says who `@name` is, and there's no other channel here, so
nothing is compared on the way.

- **Trust on first use.** The first share pins their account's root (its
  first device's id) in the sharing browser, in the same `localStorage`
  map (`arugula.control.pins`) that already pins the root of each other
  account whose machines the directory lists. A second map
  (`arugula.control.pin-meta`) keeps when each was pinned, and whether it
  was verified. Control can't rewrite either: they're on your device. The
  machine's grant keeps the root too (it's what the machine checks that
  person's devices against), so a machine you've shared from before also
  counts as a pin: sharing from a second device of yours checks against
  it.
- **A changed key stops the share.** If control names a root for `@name`
  other than the one pinned in this browser, or held by a grant to them on
  this machine, nothing is shared: the dialog says their account key
  changed since you first shared with them, with the date of the first
  share and the date this browser first saw the new key. It remembers the
  new key it saw, so their row in the list says so from then on (never
  just losing its verified mark), and a role change there stops the same
  way, until they're verified.
- **Verifying is optional.** *Verify* beside the person (or on the
  warning): their *Devices and machines…* has *Someone verifying you?*, a
  QR code of `arugula-verify:<account>.<root>` and the same as eight words
  (the first 8 bytes of SHA-256 over `arugula verify v1`, the account and
  the root, a word per byte from a fixed list of 256). Their side uses the
  root their device pinned, not control's word for it. Scanning it, or
  pressing *The words match*, pins that root (replacing a changed one) and
  marks the person verified; the mark goes if the pinned root changes.
- **Accepted risks:** control can name someone else on the very first
  share, unless you verify. Pins live per browser, so a device of yours
  that never shared with them and shares to a machine with no grant to
  them trusts on first use again. Inviting them to a team by link (#762)
  avoids trusting control at all; the dialog says so beside *Verify*.

### Hosted machines: a project's delegation

A hosted machine (a Cloud workspace, step 5) is `arugulad` in a box the
operator rents: nobody's device is there to approve its join. So an owner
approves once per project instead ("Control enrolls hosted machines under
a project delegation", aru-095; `arugula_e2e::hosted`,
`crates/control/src/hosted.rs`). This changes what control can do, inside
that project only.

- **The delegation.** An owner's own device (a browser or the CLI: not a
  machine, not a recovery code) signs `arugula project delegation v1`: the
  project, its owner (`team:<id>` or `account:<id>`), control's hosted key
  (Ed25519, in `/control.json` as `hosted_key`), when, and which device.
  For a team's project the signer must be an owner in the roster; for a
  personal project, a device of that account. Devices and machines… has
  *Hosted machines*: *Allow* signs it, *Stop* revokes it. Control keeps it
  beside the roster (`project_delegations`, in the hub, which holds the
  rosters and device chains it's checked against).
- **The key.** The hub makes its hosted key on first start and keeps it in
  `settings`, as it keeps its VAPID key. It signs hosted machines'
  certificates and public previews' grants ([below](#public-previews)),
  and nothing else. A new key ends every delegation (they
  name the old one), and owners sign again.
- **The enrollment.** When the platform makes a box, it asks the hub for
  a one-time enrollment (`HubPort::hosted_enrollment`), bound to the
  project and the workspace (`hw_…`), under the project's newest live
  delegation. Two kinds, both once only:
  - **a ticket**, made by the hub (32 random bytes), good for 15
    minutes: in the box's env (`ARUGULA_HOSTED_TICKET`) for boxes started
    fresh, loam, and testnet; for a box started from a running snapshot
    (E2B), written by the platform into
    `/home/user/.arugula-hosted/ticket` (a directory only the box's `user`
    reads) through E2B's envd, with the access token the box's create
    answered. The daemon waits 45 s for it and removes it once the hub has
    answered;
  - **the box's sandbox id** (going: for boxes whose daemon doesn't read
    the ticket file yet), which the platform passes when it creates
    the box, good for 2 minutes: a box started from a running snapshot
    (E2B) can't read the env it was made with, but it can read its own
    sandbox id (`/run/e2b/.E2B_SANDBOX_ID`). The box makes its key when it
    first sees a new sandbox id. The sandbox id is a bearer secret for those
    2 minutes: never logged, never in a URL. One enrollment per sandbox id,
    ever.

  The hub keeps only a hash of either (`hosted_enrollments`).
- **Enrolling.** The box sends `POST /api/hosted/enroll` once: the ticket
  or the sandbox id, its new public keys, and its signature over
  `arugula hosted enroll v1` (the hash, its keys, the time), so it holds
  the key it enrolls. The hub uses the enrollment up, checks that the
  delegation is still live, and signs an `arugula hosted machine v1`
  certificate with the hosted key: the project, its owner, the workspace,
  the delegation, the machine's keys and name, when. **Fail closed:** a
  second try is refused (409), even with the right key, and the machine
  that used the enrollment is removed with it, since control can't tell
  which of the two is the box; the platform hears it was taken
  (`HubPort::hosted_enrolled`) and deletes the box. The platform recording
  the same sandbox id for the same workspace again (a lost answer) gets the
  same enrollment back; for another workspace, it's taken. A key is one machine's,
  ever, and a workspace has one machine: enrolling a new box for it
  removes the old one.
- **What the box pins.** The enrollment's answer has the certificate, the
  delegation and its revocations, and who's in the project: for a team's,
  the team pin, the roster and members' certificates (it serves people as a
  team machine does); for a personal one, the account's root and
  certificates. `GET /api/hosted/trust` gives it again.
- **Trust on first use, still, for its rosters.** A hosted machine's first
  roster is control's word at enrollment: no device of anyone's is in the
  box to have checked an earlier one. On each refresh it takes any newer
  version signed by owners of the one it holds, not only the very next,
  and control serves it the latest alone. So a removal control withheld
  from a hosted machine stays withheld there, while a removal the box has
  seen holds. Walking rosters one version at a time there, as a team's
  own machines do, comes after launch; until then, keeping a removed
  person out of a hosted machine rests on control's routing, as the label
  already says: it runs the box.
- **Clients accept it for its project only** (`hosted::accept`,
  `acceptHosted` in `web/src/shell/e2e/hosted.ts`). The directory lists a
  hosted machine only to its project's people, with its certificate,
  delegation and revocations; the page checks them against what it holds
  itself (its team's roster and members' certificates, or its own
  account's chain), not control's word for the machine:
  - the delegation is signed by a device of one of the project's owners,
    trusted now (an owner who leaves the owners, or a signing device that's
    removed, takes the delegation with them: another owner signs again);
  - the certificate is signed by the key the delegation names, for that
    project and delegation, made after the delegation and before any
    revocation of it;
  - this account is in the project. A device outside it refuses the
    machine even if it's shown one.

  It's never one of an account's devices: its certificate is its own
  domain, so `Trust::evaluate` never counts it, it approves nothing, and
  its keys can't stand for a daemon or a browser of anyone's. The shell
  shows it as **Hosted · operator can read** wherever a machine's place
  is shown.
- **Routing.** Control routes to a hosted machine only its project's people
  (a locked team's: its owners), never by a share, never as anyone's own
  machine. Its signature opens only its own routes and the relay: every
  route a daemon's signature opens refuses it. It isn't in `daemons`, so
  nothing that reads a daemon's account (moves, shares, grants, Labs
  flags) sees it. It's reached only through the relay: control keeps no
  direct URL for it (the directory lists it with none), and clients try
  none, whatever a directory says.
- **Their machines, and agents** (M184). A project person's own machine
  reaches a hosted machine too, for its agents to drive it over MCP
  (`run`, `start_agent`, `read_output`, `show` there): control routes it
  only while it holds a live `cloud.drive` grant ("Grants, not
  impersonation"), and the hosted machine lets it in as it lets in that
  person's browsers. An owner's or editor's machine has full use; a
  viewer's reaches only its agents (`/api/a2a/`). When an agent block on a
  hosted machine closes, the machine sends its transcript
  (`POST /api/hosted/transcripts`, signed as itself). Just before the
  platform rebuilds a running box, it asks the box over its relay for its
  open blocks' transcripts the same way (`hosted.archive`, Arugula #209),
  and waits up to 10 seconds for them. The platform
  keeps it read only under the project (`hosted_transcripts`), in the
  clear, for the project's people to read after the box is gone. Control
  can read those, as it can read the box.
- **Revoking.** Any owner's device signs `arugula project delegation
  revoke v1`. Nothing more enrolls under it, even an enrollment recorded
  before. A revoke stays in force: control judges it once, and it holds
  after the owner or device that signed it leaves the project or the
  account; every owner's revoke is kept (one per device). Clients and
  boxes take the earliest of a revoke by an owner as owners stand now and
  control's own signed word that the delegation closed, and keep it once
  heard. The machines enrolled before stay, as a revoked device's earlier
  approvals do, until they're removed: by a project owner
  (`DELETE /api/hosted/machines/{id}`) or when the platform deletes or
  rebuilds the workspace (`HubPort::hosted_gone`, which also drops an
  enrollment nobody used). A removed machine is
  hung up on, and its key signs nothing here again. When an owner
  removes one, the hub tells the platform (`PlatformPort::hosted_removed`,
  kept in `untold_hosted_removals` until it's taken), which fails the
  workspace and ends its runs and agent sessions.

**What control can do with a delegation:** within that project, add
machines the project's people will reach and type into, and read what runs
in them (it runs the box). That's what the label says, and it's true of any
VM: whoever runs it can read its memory. So can E2B, which runs the boxes
for control: it processes what's in them, their disks and memory and the
secrets in its broker ([Who else sees it](#who-else-sees-it)). **What it can't:** add a hosted
machine to a project nobody delegated, or after the delegation is revoked,
without the project's people's pages refusing it; make a hosted machine
count as anyone's device or approve one; reach any other machine or
terminal of the project's people (their own machines check devices against
their own chains, which the hosted key isn't in). **Accepted risks:**
control writes the certificate's time, so a malicious control could
backdate one past a revocation (it runs the boxes anyway); and the page's
team roster is the one control serves, as for team machines.

### Runs on hosted machines: the standing project grant

Scheduled and event runs start on a project's hosted workspaces with every
owner's device asleep (platform step 7). An owner confirms, per project,
with a passkey, that the platform may ("One standing grant per project
starts runs", aru-099 as amended, aru-126; `arugula_e2e::project_grant`,
`crates/platform/src/run_grant.rs`, `crates/daemon/src/hosted/runs.rs`).
It's S37's standing grant with a project as its resource.

- **What it allows.** The platform may start runs, and instruct them, on
  every hosted workspace of the project, running whatever command the
  project's runs start, until the grant expires or is revoked. It never
  covers a deploy.
- **The grant (v2, DK6, #387).** `arugula project grant v2`: its id, the
  project and its owner, the project's live delegation, `resource hosted`,
  `to platform`, the powers (`runs.instruct`, `runs.start`), when, when it
  expires, and the granting owner's account. Its signature is one
  user-verified passkey assertion whose WebAuthn challenge is SHA-256 of
  those bytes, from a passkey in the account's published passkey log
  (DK3), as a deploy's approval is (DK4). No device signs it, and which
  device the person used plays no part (aru-126). The page gives 90 days
  unless the owner picks (at most 366); the platform refuses one with no
  expiry or a longer one. Devices and machines… has *Runs on hosted
  workspaces* under *Hosted machines*: *Allow runs* asks for a passkey, on
  a computer or the phone, and *Renew* (*Sign again* once the project's delegation changed) confirms a
  new grant, which takes the old one's place (one prompt), when it's about
  to expire or the delegation changed. An account with no passkey is told to add
  one first; a window with no WebAuthn (the Linux app's) is sent to a
  browser. The CLI holds no passkey, so `arugula runs grant sign` and
  `revoke` send you to the page. The platform's project settings show it,
  and offer it once the project has a hosted workspace.
- **Before DK6: v1.** An owner's browser or phone, one that's a browser
  all the way back to its account's root, signed `arugula project grant
  v1` (the same lines, `by <device>` in place of the account) with its
  device key, and revoked with `arugula project grant revoke v2`. The
  platform takes neither now (a page loaded before gets `old_grant`:
  reload), and since device keys went (#1007, #2309) no machine counts
  either: a v1 is refused as unsigned, and a device's revoke takes nothing
  back. None was live by then. Both still parse, for the history the
  platform keeps. A machine bounds every grant itself: none made ahead of
  its clock (10 minutes' slack), and none that lasts over 366 days. A
  passkey revoke is checked at its own
  time (not ahead of the machine's clock), against the passkey log of any
  of the project's people the machine pinned: a paused machine that hears
  it after its signer removed that passkey, or left, still takes it.
- **The platform keeps it, and can't make or widen it.** It stores the
  bytes and the assertion (`run_grants`), one live grant a project (not
  revoked, expired or superseded), and reads the grant back from those
  bytes only. It takes a grant only from one of the project's owners now,
  for that owner's own account, if it names the project's live delegation
  (the hub's word), and if its passkey checks out against the account's
  published passkey log at the platform's clock, from one of control's
  sites or the platform page (`Config::passkey_origins`), and the same of
  a revoke. A new grant supersedes the live one. It holds no passkey or
  device key itself; the hosted machines check again.
- **Each run carries it.** The machine's pull (`GET /api/hosted/work`, below)
  brings each run with the grant, the newest revoke of the project's grants
  under each delegation, and (a v2's) the granter's passkey log as the hub
  publishes it. `POST /api/projects/{project}/runs/start` asks the same of a
  machine over the relay (`runs.start`, a typed op), and starts nothing
  there. The machine checks, with what it pinned at
  enrollment and each refresh (the team's roster and members'
  certificates, or the account's chain; and since DK6 its people's
  passkey logs and the origins, as a deploy's box does): a v2's account is
  an owner of the project now and its passkey checks out against that
  account's pinned log at the machine's clock, from an origin it pinned
  (a v1's signer is a browser of one of the project's owners, trusted now
  and a browser all the way back); it's for the machine's own project and
  owner and names the delegation it was enrolled under; that delegation
  isn't revoked; it covers what's asked; it hasn't expired; no owner's
  revoke covers it. Of the log the platform carries, only removals after
  the pinned one count: an `added` event by sign-up or GitHub needs no
  proof, so a key only that log has never approves. A pinned log is only
  ever extended, and the origins only shrink. If any check fails, nothing
  starts and the refusal's code comes back.
- **Revoking.** Any owner confirms `arugula project grant revoke v3`
  with a passkey (the project, a delegation, `running finish` or `running
  stop`, when, the account). It names no grant: it takes back every grant
  of the project under that delegation made at or before its time, v1 or
  v2, so whoever relays it can't point it at another grant, and a grant
  made after it is a new one. The platform stops starting at once, and
  relays it to every hosted machine of the project (`runs.revoke`), and
  again with every later start. A machine checks a revoke once, when it
  first hears it, and keeps the newest
  (`<state>/run-grant-revokes.json`): after that it counts without being
  checked again, so the platform can't bring a grant back by leaving the
  revoke out, or by dropping its signer's certificate or passkey from
  what it sends. Device revokes from before DK6 still count, kept or
  relayed. The kept file fails closed: once one was kept, a missing or
  unreadable file refuses every start. It's in arugulad's state directory,
  which runs must never be able to write (M212). `running stop` also stops
  the runs going: each machine stops everything they started, and they
  fail, saying the grant was revoked.
- **It gates only what the platform starts.** People's own use of a hosted
  machine (its owners and editors) doesn't go through it.

**What control can do with a grant:** start and instruct runs on that
project's hosted workspaces until it expires or is revoked, at times it
chooses. A machine that heard a revoke keeps it; one that never heard it
(control dropped it) honours the grant until it expires, which is why it
expires. **What it can't:** make a grant, widen one (another power, a
later expiry, another project or delegation), point a revoke at another
grant, or bring back one a machine has heard revoked. Against whoever
runs control a v2 is tamper-evident, not tamper-proof (aru-126): control
sends a box the passkey logs it pins at enrollment, so it could pin a key
of its own on a box it enrolls; the hash-chained log makes that visible.

**Running one** (M212; `crates/platform/src/work.rs`,
`crates/arugulad-work/src/lib.rs`). A run is S37's operation (`arugula op v1`,
`arugula_e2e::run::Op`): a command and its arguments, or an instruction for
an agent, and a directory, for one hosted machine.

- **Only to a hosted machine.** The run's job checks that the machine its
  operation names is its hosted workspace's box. A run for any other
  machine (a person's) fails, saying so, and never reaches it.
- **The machine pulls it.** A hosted machine asks for its work every few
  seconds, signed as itself (`GET /api/hosted/work`; only a hosted
  machine's signature opens it).
  Control answers every run that's ready for it and hasn't started, at most
  20 a pull, again and again until it starts, and the project's revokes every time. A
  paused box is woken for its run. One run goes at a time on a machine.
  A run nobody asks for in 15 minutes fails.
- **Checked again on the machine.** The operation's bytes must hash to the
  run's hash; it must be for this machine, project and workspace; its
  directory must be under the box user's home and not hidden; and the
  grant must pass the checks above. Otherwise the run fails, with the
  check's name, and nothing starts.
- **At most once.** Before it starts anything, the machine makes the run's
  ledger entry (`<state>/work/ID.json`, made once, fsynced), saying
  `running`. It never starts an id with an entry again, or one whose entry
  can't be read, whatever control sends; it only sends again the reports
  control hasn't taken. A run it finds `running` after a restart with no
  pane fails ("interrupted by a restart; not run again").
- **As another user, in its own copy.** The command runs as `runner`
  (`sudo -n -u runner`, an empty environment, a pty of its own), which:
  - has no sudo, and can't read arugulad's state directory (the machine's
    keys, its enrollment, the revokes it kept) or write anything of the
    box user's;
  - reads the box user's repos through their group, and works only in its
    own copy (a clone, or a plain copy of what isn't a repo, under
    `~runner/work/ID`, which is also its `HOME`);
  - can't reach the daemon's ports, the provider's agent or the privileged
    ports on loopback (nftables or iptables rules the daemon makes before the first
    run; until they're in, nothing runs).
  When a run ends, or is stopped, everything `runner` runs is killed.
- **In a pane.** A new pane in the `runs` session, an ordinary
  pane its project's people watch as any. Its first lines and its tab say
  which run it is, the operation's hash and the exact command, with
  anything that wouldn't print as itself escaped.
- **Agent runs** are Claude Code, headless (`claude -p`), with the
  instruction, as `runner` in the run's copy. Its key is a placeholder the
  provider's proxy fills in, and its exit is the run's.
  It's told it runs headless (the end of its turn ends the run), and the
  daemon's own binary follows what it says (`arugulad _agent-run`, its
  `stream-json`): a turn that ends with background work it started still
  running fails the run, exit 75 with the reason (Arugula #552), rather
  than succeeding with no answer.
- **Reported, signed.** `running` (with the pane and the operation's
  hash), then `succeeded` or `failed` (the exit code), each signed by the
  machine (`arugula run event v1`) and kept with its signature
  (`POST /api/hosted/work/report`).

**What control can do with runs:** under a standing grant, nothing signed
by a person binds the command, so control chooses it, on that project's
hosted workspaces. Each run's events say, signed by the machine, which
operation it ran, and its pane shows it. **What it can't:** run anything on
a person's machine, run a run twice, or report a run's state for the
machine.

**Agent sessions** (thread = session, "A thread's agent session runs on the
project's hosted box", aru-115; `crates/platform/src/db/sessions.rs`,
`arugula_e2e::session`, `arugula_control_wire::work`). `@arugula` in a
project's thread starts a session on the box the project's agents run on,
as its asker, on the project's key (else the platform's, for a workspace
whose maker is on the beta's list), under the standing grant's
`runs.instruct`.

- **Only on a hosted box,** never a person's machine: nobody's mention
  wakes an agent on someone's computer.
- **Under the project's standing grant.** A session starts only while the
  project has a live standing grant with `runs.instruct` for its live
  delegation, and the box checks the grant itself before each turn,
  against what it pinned and the revokes it kept, as it does a run's. An
  owner's revoke that stops running work stops every live session at
  once (one that lets them finish lets a turn under way end, and stops
  the rest); the box keeps the revoke and stops them too, a queued
  session with no grant fails, and a grant signed afterwards doesn't bring
  them back.
- **The prompts are plain text in control** (`session_prompts`): what the
  thread asked, given to the box. Text from GitHub goes to the agent
  fenced as quoted data, with its `author_association`.
- **Reported, signed, numbered.** Everything the box says of a session (a
  state change, a heartbeat, an error, a turn's result) is signed by the
  machine (`arugula session event v1`) and numbered from 1 in the session,
  so a report can't be replayed or moved to another session; the state
  changes, errors and results are kept with their signatures
  (`session_events`, append-only). Control records only what it sees
  itself: a session nobody took fails; one whose workspace is deleted stops,
  and one whose box is rebuilt is queued again on the new box; a person
  stops one; a box quiet for 60 s mid-turn is `unresponsive` until it's
  heard from again. Those events have no signature.
- **One branch, no sends.** The box pushes `arugula/<8 hex of the session's id>-<slug>` and
  nothing else, with an installation token minted for each push and never
  written to disk (the repo's contents, never its workflows: aru-115,
  amended 2026-11-10). The platform mints it only while everyone who can
  steer the session may push to that repo on GitHub, asked of GitHub for
  each push (write or better, under the identity the hub holds for each):
  its asker, the project's owners and editors (who reply to it, set the
  workspace's setup and finish steps, and use its box), and GitHub
  reviewers whose reviews were sent to it. A session pushes only what
  each of them could have pushed themselves. No identity, a lesser role,
  an asker whose account is gone, or no answer from GitHub refuses the
  push, naming who, with the reason for the box
  (`crates/platform-chat/src/sessions/push.rs`). The PR is a draft its
  asker sends, with their one-use user token.

**Who starts one** (M256, `crates/platform-chat/src/chat/sessions.rs`): an owner
or editor of the project, on the hosted beta's list, by writing `@arugula`
in one of its channels or in the thread on one of its issues or PRs. A
viewer, or anyone else, gets a line in the thread saying why, and nothing
runs. Replies in the thread from the asker or another owner or editor are
the session's next prompts, credited to whoever wrote them; a viewer's are
only chat. The first prompt is the thread itself, with each link the asker
can read resolved to what control holds of it
(`crates/platform-chat/src/sessions/hydrate.rs`). A session stops when its
workspace is deleted or its asker leaves the project, and when it's been
done a day with no prompt (`ARUGULA_SESSION_IDLE_END`, in seconds): a done
session holds one of the six its box holds, which this frees, and the box
removes its checkout and its user's `~/.claude`. It stops too when a PR
from its branch merges (M265, whoever opened the PR, once a turn under way
is done): its card says "merged ✓", and its thread is done and leaves the
Threads view. `@arugula` again starts a new one. **Agent on this**, on a
native issue, writes `@arugula` in the issue's thread as the person who
pressed it, so it's that mention, checks and all; the session's branch is
named for the issue (`i<number>-<title's words>`). A workspace's finish step (its spec's `finish`, M261) runs on the
box after each turn, as the session's user; a turn whose finish step fails
twice isn't pushed. Each turn's report carries the agent's last message,
which control posts in the session's thread as the session's own (no
author, `via` `said:<ses>`, `crates/platform-chat/src/sessions/answer.rs`): once per report it
keeps, with no mentions, never through chat's post, so it wakes nobody
and prompts nothing.

**Which box, and what it asks** (Arugula #214,
`crates/platform-chat/src/sessions/pool.rs`, `asks.rs` and `moves.rs`). A
session runs on the workspace the project's agents run on, if someone
chose one, else its only one. With several and none chosen, it picks one
itself, of those whose spec has the repo (all of them, if none has): with a
free slot and no live session (queued, or a turn under way), one that's
awake (ready and online) first, then one asleep (woken for it); then one
awake and busy, then any other with a slot, then a full one. Within each,
the fewest live sessions, then the fewest done ones, parked or not, then by
name. A box runs
three sessions and holds six (no more than the session users it says it
has on its pull; three when it doesn't say): a done one idle 30 minutes is parked (its
box closes its agent, keeping its checkout and conversation; its card
says so) and no longer runs, and a reply to it waits for a running slot,
then opens it again (Arugula #215). The
repo is the one the ask names (`owner/name`, or a name only one repo
has), else the only one the boxes have. It asks only when it must: when
the boxes have several repos and the ask names none, an ask lists them,
and when the ask names by `owner/name` a repo the project linked that no
box has, the session's box clones it at its start. What still needs the asker (which repo, or a question the
session's agent asks) is a message in the thread, also sent to the
channel, that mentions them: an unread mention and a push, until it's
answered. It's a form there, a button per choice, and a press answers
it; a reply naming the repo still does. Only the asker answers which
repo; owners and editors answer the agent, as on its card. **Move to…**
on the card sends a queued or done session (never mid-turn) to another
of the project's workspaces with its repo, for its asker, an owner or an
editor: its next turn starts there from the thread, and from its
conversation when its old box archives the session's block first
(`hosted.archive_blocks`: that block only, since the box's other
sessions go on).

**Try 3 and reviews** (M264, `crates/platform-chat/src/sessions/tries.rs` and
`review.rs`). From a session's card, an owner or editor on the beta's list
can run it two more ways at once: two sibling sessions re-run its first
prompt on the same box, each in a slot of its own and on its own branch,
on Claude Code or Codex, as the session's asker. A sibling with no free
slot waits. Picking one stops the others; what they pushed stays on
GitHub, and the rest goes with their checkouts. `@codex review` in a
session's thread starts a read-only session that's given the session's
pushed diff (read from GitHub with the App's read token) and the thread,
both fenced as data: its box runs no finish step and pushes nothing, the
platform mints it no push token, and its reply is posted in the thread as
the review session's own message (no author, `via` `said:<ses>`: not its
asker's words, Arugula #215), after which it ends.

**What control can do with sessions:** what it can with runs, on that
project's hosted box: it chooses what each turn is told. **What it can't:**
start one on a person's machine, report a session's turn for the box, or
send, merge or approve a PR for anyone.

## What holds against control

Since aru-141, not much: control decides who reaches a machine, so a
control that turns malicious, is broken into, or has a session stolen from
it can read your terminals and type into them on every machine the account
reaches ([What control can do to your machines](#what-control-can-do-to-your-machines)).
The device-key design below held against a copied database and a relay
that logged everything; machine tokens don't, and once #1007 deletes the
device keys nothing on this page will.

What limits it:

| Control… | Your terminals |
|---|---|
| relays honestly | it reads what it relays only in memory and keeps none of it |
| mints a token for someone, or for itself | they get the role it names on that one machine, for a few minutes; each token opens one channel; the machine logs the session in `remote-sessions.jsonl`, which its owner reads on its Settings page or with `arugulad sharing log` |
| mints owner or editor tokens on a machine with remote input off | they come in as viewers, whatever is shared with them: only `arugulad sharing remote-input on`, on the machine, lets them type again |
| asks a deploy's box to let someone in | refused by the box, whatever the token says |
| wants a deploy, a standing run grant or an owner change | needs a passkey assertion from a person, over the action's bytes; an agent holds no passkey |
| serves a **modified web client** | can read and do whatever that client can, as it could before |
| runs a **hosted machine** | can read what runs in it: it runs the box (labelled "Hosted · operator can read") |

The last two rows were the limits of the old promise too. The browser
client at control's address is JavaScript that control serves, and a page
can't check its own code. That applies to any browser or phone that opens
control's page, and to the desktop app once it's joined. It doesn't apply
to a daemon's own page (`http://127.0.0.1:7681`, or its tailnet name), the
desktop app before it's joined, `arugulad` or the CLI. The platform page on
`app.arugula.io` holds no key and reads what control holds anyway.

To keep control out of a machine altogether, don't join it to control, or
run `arugulad leave`, and reach it from its own page over your tailnet.

## Channels

**Pattern.** Noise `IK` with `25519`, `AESGCM` and `SHA256`.

- The client always knows the daemon's static key: it comes from the
  directory as part of the daemon's signed certificate. So IK applies, and
  attach takes one round trip:
  ```
  -> e, es, s, ss   + payload   (client static encrypted to the daemon)
  <- e, ee, se      + payload
  ```
- AES-GCM rather than ChaCha20-Poly1305, because WebCrypto has AES-GCM and
  not ChaCha. The browser then ships no crypto code: the whole initiator is
  [about 190 lines](../web/src/shell/e2e/noise.ts) over `crypto.subtle`.
- **Prologue:** `"illogical/1\n" ‖ daemon id ‖ "\n"`, frozen with the
  signing domains (`crates/e2e/src/frozen.rs`). If the relay splices a
  client onto the wrong daemon, the handshake fails.
- **Message 1's payload** is encrypted to the daemon's static key only, so
  it is replayable. A device's own channel sends an empty one. It never
  carries input, method calls or intents. A block's channel carries its
  grant there instead ([Block channels](#block-channels)), and a public
  preview's its public grant ([Public previews](#public-previews)), which
  only say who may open the channel. A channel opened with a machine token
  (aru-141) carries `{"machine_token": "<jwt>"}` there (`TokenHello`),
  under a static key made for that channel, which the daemon ignores. The
  web shell does this for every machine (#1007): it takes each machine's
  Noise key from the directory's `noise` (a hosted machine's from its
  certificate), and asks control for a token
  (`POST /api/machines/{id}/token`) for every try that sends message 1,
  since the daemon takes each `jti` once. A `machine-token` refusal
  (expired, already used) gets a fresh token and one more try on the same
  way (`web/src/shell/e2e/channel.ts`, `E2ESocket.connect`).
- **Message 2's payload** on a device's own channel is the daemon's clock,
  `{"now": <ms>}` (`Welcome`), or a refusal,
  `{"ok":false,"refused":"unknown-device","message":"…"}` (`machine-token`
  for a token it won't take). The `hello` tree
  comes after the handshake, as the first message on the channel.

**Framing.**

- On WebSocket, one binary message is one Noise message.
- On a mux stream (the relay's splice), each Noise message is
  `len (u32 BE) ‖ bytes`.
- Plaintext starts with one byte: `0` means this chunk ends a message, and
  `1` means more follows. That covers snapshots over the Noise limit of
  65,535 bytes. Senders chunk at 16 KB.
- A message, once joined, starts with its kind: `T` (the protocol's JSON),
  `B` (its binary frames), `Q` (an HTTP request) or `R` (its response).
  One channel carries what a page does over `/ws` and its API calls.

**Costs, measured in the spike:**

| | Result |
|---|---|
| Handshake bytes | 96 out and 48 back, plus payloads |
| Handshake CPU, both ends, Rust | about 370 µs |
| Handshake in Chrome, WebCrypto | 0.7 ms (key already loaded) to 6 ms (first use) |
| 1 MB burst | 0.098% wire overhead; 805 MB/s encrypt plus decrypt in Rust; 390–460 MB/s through Node's WebCrypto |
| Keystroke | 1 byte becomes 17 (plus framing); 0.4 µs |

Encrypting the tailnet path too costs nothing anyone will notice, and it
keeps one code path.

**Rekeying.** Noise's 64-bit counter never wraps on a terminal stream.
Channels are re-handshaken on every reconnect anyway.

## Shared sessions: per-viewer channels

The plan suggested a session key wrapped for each member device. The spike
compared that with plain per-viewer channels, for 10 MB of output in 4 KB
writes:

| Viewers | Per-viewer: daemon CPU | Per-viewer: daemon uplink | Session key: CPU | Session key: uplink |
|---|---|---|---|---|
| 2 | 13 ms | 21 MB | 6.5 ms | 10.5 MB |
| 5 | 33 ms | 53 MB | 6.5 ms | 10.5 MB |
| 20 | 130 ms | 211 MB | 6.6 ms | 10.5 MB |

- **CPU doesn't matter** either way.
- **Uplink does, at scale.** With per-viewer channels the daemon sends one
  copy per viewer. A session key saves that only if the *relay* fans the
  one copy out, and that means:
  - the relay does per-viewer flow control (today it's per stream on the
    daemon);
  - snapshots and "from now" history still go per viewer;
  - revoking someone needs a key rotation that every remaining device
    acknowledges.
- **Decision: per-viewer channels.**
  - Teams are for small groups (2–5 people). Five viewers of a busy build
    log cost five times its output on the daemon's uplink, which a home
    connection carries.
  - Per-viewer channels mean one mechanism for direct, relayed and shared
    access, and revoking someone is instant: close the channel, refuse the
    key.

### Fan-out later, if ever

The trigger: relayed sessions regularly have more than 5 viewers, or a
daemon's uplink saturates on shared output. Then:

- add a group frame (output only, sealed with a per-session key and
  distributed through each viewer's channel);
- the relay fans group frames out;
- everything else stays per channel.

Nothing in this spec blocks it.

## The relay

Control's relay is the daemon's WebSocket-and-mux transport (`relay_ws.rs`,
first built for the dial-out tunnel of M4c, since removed) with control at
the home end:

- An enrolled daemon keeps one WebSocket to `wss://control/api/relay/dial`,
  authenticated by a request signed with its daemon key (`x-arugula-auth`,
  `arugula_e2e::cert::request_auth`). (The spike
  trusts `?pub=`; the real one checks the key against the account's chain.)
- A client connects to `wss://control/api/relay/c/<daemon id>`. A page opens
  `wss://control/api/relay/m` once instead, and carries each daemon's channel
  inside it as a numbered one. Control checks that
  the account may reach that daemon (metadata it has anyway), opens a mux
  stream and splices the two. It forwards opaque Noise messages and counts
  bytes per account (for fair use and the meter).
- The mux is the same one: per-stream credit, 256 KB windows, 16 KB
  frames.

**Measured** (spike relay on Fly, `shared-cpu-1x`, 256 MB):

| Path | Keystroke round trip p50 | 1 MB burst |
|---|---|---|
| Loopback, relay on the same machine | 36 µs | 1.1–1.8 ms |
| geek → Fly ord → geek | 51.6 ms | 208 ms |
| geek → Fly ewr → geek | 18.7 ms | 99 ms |
| geek → Fly ewr (echo only) | 9.1 ms | — |
| Phone on cellular → Fly → geek | pending phone run | |

- A relayed round trip is about the client↔relay round trip plus the
  relay↔daemon one. Compared with the direct path, the relay adds about
  one relay↔daemon round trip (minus whatever the triangle saves).
- **So a relay adds least in the region nearest the daemon.** From geek,
  ewr adds about 9–19 ms; ord added 52 ms.
- **Hosted control is one machine on Fly,** in ewr
  (`packaging/control/fly.toml`). It holds every daemon's mux in its memory
  (`Relay` in `crates/control/src/relay.rs`), and every daemon and client
  connects to it, wherever they are. Self-hosted control is one process too.
- **Capacity:** one relay process held 1,000 concurrent channels to one
  daemon. Each typed once a second, with p50 0.9 ms and p99 7 ms, 0
  failures, and 115 MB RSS on loopback. Streams are cheap; uplink
  bandwidth is the limit.
- **Cost:**
  - a `shared-cpu-1x` relay is about $2 a month and has headroom for
    thousands of channels;
  - egress is $0.02/GB in North America and Europe;
  - an active terminal user-hour is roughly 2–50 MB (typing, an agent's
    output, a few attaches), so **$0.0001–0.001 per active user-hour**.

  Relay traffic can be included in every plan; fair-use caps exist for
  abuse, not margin.

**Found and fixed on the way: Nagle.** `axum::serve` leaves Nagle on, and
the mux writes frames back to back (OPEN then DATA, DATA then GRANT), so
the second frame waited for the peer's delayed ACK. That was 40 ms on
every request and keystroke through the dial-out tunnel (`/h/<name>/…`,
since removed) on the home daemon at the time: 41.7 ms against 1.4 ms
direct. The daemon now sets
`TCP_NODELAY` on every accepted connection, and relayed requests take
2.0 ms. Control's relay does the same.

### Direct paths, and Chrome's Local Network Access

The client tries the tailnet or LAN URLs from the directory first, then the
relay. The spike found a wrinkle:

- **Chrome (153) blocks a public origin from connecting to a private
  address**, and that includes the tailnet's 100.64.0.0/10:
  `net::ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKS`.
- A page served by control (`https://control.arugula.io`)
  therefore can't open `wss://geek.<tailnet>.ts.net` until the user grants
  the *local network access* permission. Granting it worked in the spike.
- **So control's web client:**
  - has no step of its own for the permission: it tries each direct URL the
    directory lists, for 1.5 seconds each (`web/src/shell/client.ts`), and
    whatever Chrome does about the permission happens then;
  - falls back to the relay when it's denied, or until it's granted;
  - doesn't need the permission when served by a daemon itself, as today:
    that page is on the tailnet already.

The host chip says "direct" or "relayed" either way.

## Read-only links

- A link is
  `https://control/#link=<daemon id>.<daemon's Noise key>.<X25519 private key>.<its public key>[.<when it ends, ms>]`,
  the keys in hex (`makeLink` in `web/src/shell/control.ts`).
- Making one: the sharing device generates the key pair. Its public key
  goes to the daemon as a **link principal** (viewer of one session,
  expiry, "from now" by default), signed by the sharer's device.
- Opening one: the page reads the fragment, uses it as its Noise static key
  and connects through the relay. The daemon finds the key among its link
  principals and serves that session read-only: a branch of its own
  (`Control::link`, `e2e.rs`'s `serve_link`), with no device certificate
  involved (#2307). Remote input off doesn't change it, and the remote
  sessions log says it came `by` `link`, as a `viewer`.
- An owner of the machine revokes a link (`DELETE /api/links/{id}`), and
  that, or its expiry, removes the principal and closes its channels.
- **Control sees** that a link to that daemon was opened
  (`/api/relay/link/<daemon id>`), not which link, and never the key:
  fragments are never sent in requests. What the link shows still passes
  through the relay, and the daemon's key in the link came from control
  when it was made, so don't count on a link to keep control out.
- **Link previews:** an unfurler that ran the page's script would see the
  fragment. The spike's share page reports what a script-running fetcher saw:

  | Previewer | Fetched the page | Ran its script (saw the fragment) |
  |---|---|---|
  | Slack | pending | pending |
  | iMessage | pending | pending |

  Whatever the results, the page does nothing with a `#link=` fragment
  until someone presses *Watch this session* in a window that has the
  focus (`waitForLinkOpen`, `web/src/shell/ui/link-note.tsx`): no fetch,
  no key read, no channel. A script's click doesn't count, and a headless
  previewer never clicks.

## Block channels

M50 (#150, from S27): a port or editor block opened on any joined machine
shows in control's page. Control serves each block an origin of its own,
`https://b-<key>.<block domain>`, whose service worker carries the
block's requests over a Noise channel to the daemon. That origin holds no
device key, so it opens the channel with a grant
(`crates/e2e/src/block.rs`):

- Control's page makes a one-off X25519 key for one block and signs, with
  its device key:

  ```text
  arugula block grant v1
  daemon <daemon device id>
  block <block id>
  key <the one-off key's public half, hex>
  expires <ms since the epoch, by the daemon's clock>
  by <signing device id>
  ```

  It hands key and grant to the block's frame by `postMessage`.
- The frame does the handshake with the one-off key as its static key and
  puts `{"grant": …}` in message 1's payload. The daemon checks it before
  answering: this daemon, the handshake's key, a device it trusts to open
  channels, the signature, not expired by its own clock and good for at
  most ten minutes more, a block it has. Message 2's payload is
  `{"ok":true}` or `{"ok":false,"refused":"<code>","message":"…"}`,
  and a refused channel closes. A client reads message 2 before it treats
  the close as a failed handshake; `expired` means "ask for a new grant".
- A replayed message 1 gets an answer nobody can read: message 2 and the
  channel need the one-off key's private half.
- The expiry comes from the daemon's clock, which the page learns over its
  own device channel (message 2's payload there is `{"now": <ms>}`), never
  from the frame, whose code could stretch its own grant. Expiry gates new channels; an open one lasts until it, the
  block, or the device's trust ends.
- **Or the hub signs the grant** (#1001), for a page with no device key: it
  asks `POST /api/machines/<id>/block-grant` with `{"block", "key"}` (the
  one-off key's public half, hex) and gets `{"token", "expires"}`, a JWT
  signed with the issuer keys, like a machine token
  (`crates/control-wire/src/machine_token.rs`, `BlockClaims`):

  | Claim | Meaning |
  |---|---|
  | `iss`, `sub`, `aud`, `name`, `iat`, `exp`, `jti` | As a machine token's: the hub, the account, the machine, five minutes |
  | `use` | `block`, never `machine`: a block grant opens no machine's channel, and a machine token no block |
  | `role` | The account's role on the machine. The hub gives one only to an owner (or a hosted machine's editor) |
  | `block` | The block's pane id |
  | `key` | The one-off key: the daemon refuses the grant from a handshake with any other |

  The frame puts `{"block_token": "<jwt>"}` in message 1's payload. The
  daemon checks it as a machine token (signature, issuer, this machine,
  its life) but for `use: "block"`, then the key, then that the role gets
  in as its owner with remote input on (`e2e::token_owns`), then the
  block, and answers in message 2 as above. It doesn't take the grant
  once: the frame's worker and its pages each open a channel with it, and
  a copy without the key's private half opens nothing, as with a device's
  grant. A channel it let in closes when remote input goes off, and is a
  line in `remote-sessions.jsonl` (`by: "block-grant"`). A daemon that
  takes these says `features.block_grants` in `/api/host`; on an older
  one, or where the hub gives none, a page with a device key signs the
  grant as before. With remote input off, only a grant from one of the
  machine's own account's devices opens a block, and a channel another
  person's device's grant opened closes.
- Once open, the channel carries S27's frames (`arugula_e2e::block::wire`):
  HTTP requests the daemon answers from its block proxy (`sites.rs`), and
  the page's WebSockets. The daemon's side is `crates/daemon/src/block_channel.rs`.

### Block origins

Control's side is `crates/control/src/blocks.rs`, on when
`ARUGULA_CONTROL_BLOCK_DOMAIN` is set (docs/control-ops.md);
`/control.json` then says `"block_domain"`. A block's origin is
`https://b-<site_key>.<block_domain>`, with `site_key` from the block's
state (the daemon's `Site::site_key`). There control serves only:

| Path | What |
|---|---|
| any navigation the worker didn't answer | the bootstrap page: `<meta name=arugula-control content="<control's origins>">` and `/.arugula/boot.js`, under `default-src 'none'; script-src 'self'; …; frame-ancestors <control's origins>` |
| `/.arugula/boot.js`, `/.arugula/sw.js`, `/.arugula/shim.js` | `web/src/shell/block/`'s scripts; the worker gets `Service-Worker-Allowed: /` and no CSP |
| any request with `Service-Worker: script` | `self.ARUGULA_APP_SW="<path>";importScripts("/.arugula/sw.js")`: the app's own worker, run inside the block's |
| `/.arugula/relay?d=<daemon id>` | the block's channel through the relay, for a socket whose `Origin` is the block's own |
| anything else under `/.arugula/` | 404 |
| anything else | 503: the worker wasn't in the way |

Control's page, cookies and API never answer on a block's origin, and
nothing under the block domain that isn't a block's origin answers at all.
The relay can't read the grant, so it relays ciphertext to the named
daemon for anyone, with limits instead (docs/control-ops.md); an unknown
daemon and one that isn't connected get the same 404.

### The frame's contract with control's page

The bootstrap page, the worker and the shim (`web/src/shell/block/`) talk to the
page that framed them with `postMessage`. Every message carries
`arugula: "arugula-block"` and `v: 1`.

- **The frame asks** `{arugula, v, ask: "hello"}` on its first load and
  `{arugula, v, ask: "renew"}` when its grant was refused as `expired`.
  The bootstrap page sends it to each of control's origins from its
  `<meta name=arugula-control>`, so only the real parent receives it; later
  asks go to the origin that answered.
- **Control's page answers** the frame only when `event.source` is the
  `contentWindow` of a frame it made, and `event.origin` is the origin it
  gave that frame. It answers for that frame's block only, whatever the
  message says, and posts to that origin only:

  ```ts
  frame.contentWindow.postMessage({ arugula: "arugula-block", v: 1, creds }, blockOrigin);
  // or, when it can't: { arugula: "arugula-block", v: 1, refused: "<a sentence>" }
  interface Creds {
    daemon: { id: string; noise: string }; // device id, Noise key (hex) from a checked cert
    key: { pkcs8: ArrayBuffer; pub: string }; // a new X25519 key: PKCS#8, public half hex
    grant?: Grant; // arugula_e2e::block::Grant for key.pub, expires by the daemon's clock
    token?: string; // or the hub's block grant for key.pub (#1001), sent as {"block_token"}
    route: "relay" | string; // "relay", or a wss://…/e2e URL straight to the daemon
  }
  ```

  A new key and grant each time; a device's grant at most ten minutes
  ahead of the daemon's clock, the hub's five minutes by its own.
- **The frame accepts** an answer only from `window.parent`, at one of
  control's origins, and keeps `{creds, parent: event.origin}` in its
  origin's IndexedDB (`arugula-block`). Its worker takes them from the page
  over a `MessageChannel` (`{arugula, v, held}`), and asks its pages for a
  renewal with `{arugula, v, ask: "renew"}`.
- **The frame says when it can't load** the block (no service worker in a
  cross-site frame, the parent refused, the worker never answering):
  `{arugula, v, failed: "<a sentence>"}`, to each of control's origins.
  Control's page, checking source and origin as above, then shows the
  daemon's own block site where it has one (`--block-listen`), with a line
  saying why, or says there's none.
- `route: "relay"` connects to `wss://<the block's host>/.arugula/relay?d=<daemon id>`.
  A `wss://…/e2e` route that doesn't connect is tried once more through
  the relay. S27 kept WebKit on the relay until the worker's direct path
  is measured in real Safari.
- **Chrome's Local Network Access** (#849): a tailnet's 100.64.0.0/10 and
  a LAN are "local", and Chrome checks WebSockets since 147. Control's
  page frames a block with `allow="local-network; local-network-access"`,
  so a page in the frame may take the direct route, asked on control's
  page's behalf (which has the permission when its own channel went
  direct). A service worker is checked against its own origin's
  permission, which a block's origin never has and a worker can't ask
  for, so in Chrome 147 and later the worker doesn't try the direct route
  (`workerDirectBlocked`): the block's requests go through the relay, its
  pages' WebSockets direct.
- **The frame says which way it connected**, since that fallback asks
  no one: `{arugula, v, route: "direct" | "relayed", why?, ws?}`, to the
  origin in `Held.parent` (#150, PR 5). `why` says why not direct when
  the route was (the error and how long it took, or why it wasn't
  tried), and `ws: true` marks the pages' own channel (their WebSockets)
  rather than the worker's. The worker tells its pages each time it
  opens a channel, and a page that loaded after the channel opened asks
  it (`{arugula, v, ask: "route"}`, page to worker); the page's shim
  passes it on, and tells its own when it opens one. Both log to their
  console too. Control's page hears it with the same checks as an ask
  (source, origin, that frame's block, tag and version, and a route it
  knows) and shows it on the block and in the host menu. It's the
  block's word, and the block's own pages could say anything, so it's
  for showing only; nothing is decided by it.

### Control's page, the parent

`web/src/shell/blocks/through-control.ts` and `block-frame.tsx` (#150, PR 4):

- **When:** a port or editor block whose state has a `site_key`, on a
  machine this page reaches through a control whose `/control.json` says
  `block_domain`: a hosted machine's too (M186). The frame is `<page's scheme>//b-<site_key>.<block
  domain>[:<page's port>]` plus the daemon's `src` made a path.
- **The editor's `src`:** code-server opens a file from VS Code's
  `payload` (`[["openFile","vscode-remote://<host>/path"]]`), where the
  host must be the page's own. The daemon builds `src` for its own block
  site, or as a path with an empty host when it has none; the parent puts
  the block origin's host into every `vscode-remote://` of `payload`
  (`blockSrc`). The page that frames a block picks its origin, and the
  same block can be open on the daemon's own page and on control's at
  once, so the daemon doesn't learn control's block domain for this.
- **The grant:** a new X25519 key (extractable, handed over as PKCS#8) and
  a grant signed with the device's Ed25519 key, for that frame's block
  only. Expiry is the daemon's now plus five minutes; the daemon's now is
  its `{"now"}` from the device channel's message 2, plus the time since on
  `performance.now()`, so this device's wall clock never counts. No clock
  (a daemon too old to send one, or not connected): the frame gets
  `refused`.
- **The route:** the daemon's `wss://…/e2e` when this page's own channel
  went there directly, except in WebKit (Safari, every iOS browser,
  WebKitGTK); else the relay.
- **The device channel** (`web/src/shell/e2e/channel.ts`) reads message 2 before
  it treats a close as a failed handshake, so a refusal with the close
  reads as one.
- **Which way it went** (`web/src/shell/blocks/block-route.ts`): each block
  through control shows "direct" or "relayed" from its frame's `route`,
  or "own site" once it fell back to the machine's own block site, in its
  bar. That's the worker's channel (the block's
  requests); its tooltip adds why not direct, and which way the pages'
  WebSockets went (`data-block-route-why`, `data-block-ws-route`), and
  control's page logs each to its console. The host menu's *This machine* section sums them
  up ("Blocks: relayed", "Blocks: 1 direct, 1 relayed"), in the words
  the host button uses for the machine's own channel. A block on the
  daemon's own page says nothing.

### Hosted machines' previews

M186 (#1247, aru-097): a dev server in a hosted workspace shows in a
browser block for the project's people, the same way as any machine's:
on a block origin, through the hosted machine's relay socket.

- **The hosted daemon** reads `block_domain` and control's URLs from
  `/control.json` on each refresh, as other daemons do, so its port and
  editor blocks get sites reached by block channels (it never has a block
  listener).
- **Control relays** a block's socket to a hosted machine it knows and
  that's connected, metered against its project, as the machine's own
  socket is. It doesn't wake a paused box for a block socket: the page's
  own channel, which has a session, does that (M182). A removed machine
  is unknown.
- **Members only.** The relay has no session on a block origin, so the
  daemon decides, as for every block: a grant counts only when it's signed
  by a device it lets open blocks. On a hosted machine that's a device of
  one of the project's owners or editors, from the roster or the account it
  pinned (a locked team's: its owners). A viewer's, an outsider's, or a
  removed device's grant is refused (`untrusted`), and a page with no
  device signed in has nothing to sign one with.
- **Never the provider's preview URLs.** E2B's are public by default and
  need a header browsers can't send. A test (`no_provider_preview_urls`
  in `crates/control/src/blocks.rs`) keeps their hosts out of the code.
- **Public previews (M187)** are a separate path (below): a port a member
  makes public is served through the relay on a registrable domain of its
  own, never under the block domain, since every block origin shares a
  site with every other.

### Public previews

M187 (#1248, aru-097): a port of a hosted workspace that one of its
project's owners or editors makes public is open to anyone, signed out,
at `https://<id>.<preview domain>` (`ARUGULA_PREVIEW_DOMAIN`,
`arugula.site` for the hosted one).

- **Not end to end.** A stranger has no device key to sign a block grant
  with, so control opens the channel itself. Control terminates HTTPS for
  the preview domain and brings each request to the hosted machine over
  its relay socket, on a block channel whose message 1 carries a public
  grant (`arugula_e2e::preview`) instead of a block grant. **Control sees
  a public preview's traffic in plain text.** That's acceptable because the
  page is public: anyone can load it. Members' previews (above) stay end
  to end on block origins, and nothing about them changes.
- **The grant** is signed with control's hosted key, the key the project's
  delegation names and the machine already trusts for its own
  certificate, under a first line of its own (`arugula public preview
  grant v1`). It names the machine, one port, the preview's id, the
  one-off key doing the handshake and an expiry (at most ten minutes from
  the machine's now, as block grants). It names no block.
- **The machine decides too.** It serves a public grant only when it's a
  hosted machine, the grant checks out, the port isn't one of the daemon's
  own, and control, asked at most every 20 seconds (`GET
  /api/hosted/previews`, signed as the machine; the platform answers),
  says that port is public under that id now. If control can't be asked,
  nothing is served. An open channel (a WebSocket) is checked again every
  20 seconds and closed once the port isn't public. So a preview turned
  off stops within a minute even while control's own cache (15 seconds)
  lags. Which other port is public is control's word, though: the grant is
  control's signature and the list is control's unsigned answer, and the
  machine refuses only its own ports by itself. Against a lying control
  the port list is a limit, as the label says: it runs the box.
- **The id** is 32 random hex characters, made fresh each time a port is
  made public and kept while it's renewed: never the workspace's id, and a
  link that was turned off stays dead. It's in `hosted_ports.public_id`
  (platform migration 0024), with who made it public or last renewed it
  (`public_by`) and until when (`public_until`, 7 days later). Nothing has
  to run when it passes.
- **What crosses.** The request's headers, less hop-by-hop ones and what
  says who or where the visitor is (`Fly-*`, `X-Forwarded-*`,
  `Forwarded`, `Via`, `CF-*`). Its cookies are the preview's own: nothing
  of control's is ever sent to this domain, which shares no site with
  `arugula.io` or `arugula.run`. An answer's `Set-Cookie` loses any
  `Domain`, so a server can't set a cookie for another preview that way.
  A preview's own script still can, for the whole of `arugula.site`, and
  the browser then sends it to every preview it visits: a limit until
  `arugula.site` is on the Public Suffix List, which is being asked for.
  A preview can't read another's cookies, and nothing of control's lives
  there. The machine passes requests from the preview's own pages
  as local (`Origin` and `Referer` rewritten, as for blocks), but leaves a
  request from another site with its own `Origin`, so the dev server's own
  checks still see it. A WebSocket through a preview arrives with a local
  `Origin` whichever site opened it, so a dev server's Origin check on its
  sockets tells it nothing there; a preview's sockets carry no cookies
  either way. It adds no frame rules of ours.
- **Asleep.** A paused box isn't woken for a stranger: control answers
  503 with a short page that says it's asleep. A member opening the
  workspace wakes it (M182).
- **On control's side** (`crates/control/src/previews.rs`): the preview
  host reaches nothing of control's (no page, cookie, session or API). It
  takes 20,000 requests an hour per client address and 64 at once per
  preview, and its traffic is metered against the project, as block
  sockets are.
- **Who.** A project's members list its workspaces' ports; its owners and
  editors make one public, renew it and turn it off (`arugula cloud
  preview`). The operator lists every public preview and takes any down
  at once (docs/control-ops.md, "Public previews").

### Machines with no block flags

Without `--block-listen` the daemon still keeps a block site per port and
editor block (`sites::Scheme::Channel`): no listener and no name of its
own, reached only by block channels. Each refresh reads `block_domain` from
control's `/control.json`. `GET /api/host`'s features say `blocks` (its own
block sites, which its own page can show) and `block_channels` (joined to a
control with a block domain). Control's page offers ports and editors when
either is on; the daemon's own page only with `blocks`. A new port or
editor block is refused when neither is on; one restored at startup keeps
its site, since control's answer may not be in yet.

## Push

RFC 8291 encryption needs only the subscription's public parts
(`p256dh`, `auth`). Decrypting needs the browser's private key, which never
leaves it. So:

- **Subscribing:**
  - devices subscribe once, with control's VAPID public key as the
    `applicationServerKey`;
  - the device hands control `{account, device, endpoint, p256dh, auth, at}`
    (`illogical push v1`), unsigned (#2307): machines trust control
    (aru-141), so control vouches for it. Before, a device signed it with
    its `sign` key so control couldn't swap in a `p256dh` of its own; a
    subscription stored then keeps its signature, which nothing checks now.
    `device` is the subscribing device's id, if it has one, so an owner's
    machine can wake it as a hand (S33).
  - `GET /api/daemon/push-subs` lists with the subscriptions each of their
    accounts' role on the machine (`roles`: `owner`, `editor`, `viewer` or
    `guest`, as a machine token would say it), and only for accounts that
    may reach it. The daemon takes each as that role's person, whatever
    signature it carries; a control that leaves `roles` out gets none taken.
    A daemon from before 0.70.28 takes only signed ones, so it doesn't push
    to a browser that subscribed after its page stopped signing. Control
    could swap a subscription's keys and read its notifications, as it
    could read the terminals.
- **Sending:**
  - the daemon takes control's word, and encrypts the payload (today's
    `push::encrypt`);
  - it hands control `{endpoint, body}` in a signed
    `POST /api/daemon/push`;
  - control signs the VAPID JWT and posts it.
- **The iPhone app (#1260):** its push service is APNs. It subscribes with
  its native login, unsigned, at its device's address there
  (`https://api.push.apple.com/3/device/<token>`, or the sandbox's from a
  development build), with an ECDH key and a secret it made and keeps in a
  keychain group its Notification Service Extension shares. A native login
  may subscribe only that kind, and a page may not. Control sends APNs,
  signed in with a token from the team's APNs key, an alert that says only
  that something came, with the ciphertext beside it (`e`); the extension
  decrypts it on the phone and shows the real words. A ciphertext that
  doesn't fit in APNs' 4 KB goes without it, as that alert alone.
- **What control and the push service see:** endpoint, size and timing.
  Control logs the daemon, its account and the push service's status.
- **Control's own notices:** a new device waiting for the account, someone
  asking to join a team or joining on an invite (to its owners), a machine
  someone wants to share, and news of the account or its teams (a reset, a
  member's account deleted). Control encrypts these itself. They say what happened ("A new
  browser wants into your account", "Ada asks to join Acme"); approving
  still happens on the page.
- **Chat's pushes (M122):** control sends these itself, encrypted to each
  subscription, since it holds the chat anyway (S41 decision 5): who, where
  and the first 200 characters ("jake mentioned you in #general", "jake
  wrote to you"), tagged `chat-<room>` (`chat-<room>-t<parent>` for a reply
  in a thread) with the room for the tap. What
  pushes follows the room's level (#113): all messages, mentions only or
  nothing, with the person's defaults for DMs, channels and threads. A
  mention, `@channel`, `@here` or one of the person's keywords counts as a
  mention. Not your own posts, a room you have open, or a room (or a thread
  of it) you were pushed for in the last minute, and nothing while do not
  disturb is on (a snooze or quiet hours, #115), unless the sender of a DM
  asked to notify you anyway. A reminder on a saved message is one push, tagged
  `saved-…`, do not disturb or not. Reactions, pins, system lines and typing push nobody.
- **What someone hears:** an account turns three kinds on or off
  (`/api/push/prefs`, the *Push:* items under *Notify this device*), for
  every device it turned on:
  - **Chat:** the platform's `chat-…` pushes.
  - **Machines:** what daemons relay. Control stops handing a daemon the
    subscriptions of someone who turned these off, and holds back a relay
    from a daemon that hasn't fetched since (answering 204).
  - **Projects:** the platform's other pushes (inbox, deploys, runs,
    workspaces, a saved message's reminder).

  Notices about the account always go: control's own, and the platform's
  `agent-token-…` and `client-secret-reads-…`. Control can tell the kinds
  apart without reading a daemon's push: it knows who sent it.
- **Checking it (#468):** the platform's pushes other than chat's go only
  to a subscription control took unsigned from the signed-in person, or
  one signed by one of the account's approved devices, from no revoked
  device, so a subscription from a key control no longer approves is
  skipped. `POST /api/push/check {endpoint?}` says how many
  subscriptions the account has, how many those pushes may go to, and
  whether control has this device's and may use it; the page hands this
  device's over again when control has none it can use. *Send a test notification* (`POST /api/push/test`) goes to every
  subscription, whatever the account chose to hear, and says what became
  of it. Control logs one line per push (account, tag, how many
  subscriptions, and each one's outcome: sent, gone, error or skipped),
  never an endpoint, key or what it said.

This is confirmed by construction: the daemon's existing RFC 8291 encrypt
plus a separate VAPID signer is exactly what the RFC allows. The push work adds the
handoff.

## Identity

Signing in proves who the account is. It doesn't make a device trusted:
only an approval does.

- **First:** GitHub OAuth, and passkeys as a first-class login (the same
  passkey can supply PRF).
- **Later:** Google OAuth, and email magic links for invitees.
- Control's session cookie is for control's API only (directory, approvals,
  invites). Daemons never accept it.

### Page-only actions need a browser and a passkey

A CLI's login is a file on its machine, where an agent can read it: a
`cli` device's key that signs its requests, or (#1018, the default since
#1151) a session from a browser's Allow whose kind is the CLI's
(`sessions.via = cli`: it asked `/auth/app` with the `cli` feature; one
from an older CLI, which sends no User-Agent, counts as one too). Either
is a session only where routes.toml's `clients` lists `cli`
(`clients::gate`, 401 `page_only` elsewhere), so each route says whether
a CLI may call it, and one that approves, grants a passkey's power or
changes who may reach what leaves `cli` out. The platform hears a CLI's
session as a CLI, which never approves a deploy. What only the page does
takes the page's session cookie alone (`auth::PageSession`):

- allowing the desktop app's or a CLI's sign-in (a CLI could otherwise
  allow a sign-in it started itself and redeem it for a session); the
  Allow screen says which one asks;
- enrolling and approving devices, and machines' joins;
- recovery codes;
- adding a passkey (which reads the cookie itself, `session_of`).

A native app's login (#1247) is the same kind of thing on a phone. A phone
has no browser on its own computer to hand a grant to a loopback port, so
the app asks `/auth/app` with the `native` feature and a `callback`, which
control takes only as one of the app's own URLs exactly (today
`arugula://signin`; a universal link once the app is in the site's AASA,
#604). The app opens the page in the system's sign-in sheet
(`ASWebAuthenticationSession`, or a Custom Tab on Android); Allow sends
the sheet to `arugula://signin?ticket=<id>&grant=<grant>` (the page goes
there only for a native app's sign-in, and only with that ticket and a
grant), and the sheet hands it to the app that opened it. Any app could
claim the scheme, so the grant alone redeems nothing: the app redeems it
from its own code with the verifier only it holds, once, as the CLI does.
Its session is a native app's (`sessions.via = native`): a session only
where `clients` lists `native`, with `--native-clients` on; the platform
hears it as a CLI's, so it approves no deploy and signs no standing grant
whatever its row lists, and it takes none of the page-only actions above.
Those stay with the page until the app has passkeys of its own (#604).
The app's Settings, the web's in a web view of its own (#1420), signs in
from its session with a one-use code (`/api/handoff`). That web session
(`sessions.via = handoff`) is refused what the desktop app's window is,
and allowing a sign-in and approving a machine's join or a device as
well: what the app's own login can't approve, its Settings can't either.
It says to do those in a browser.

The desktop app's first-run sign-in (First run v2, Arugula #2449) skips
the Allow screen, and adds its machine's join without asking, only on
control's word. The app keeps a nonce and asks `/auth/app` with
`auto: {nonce: sha256(nonce), join: CODE}`. It opens this site's page in
a sign-in sheet (`ASWebAuthenticationSession` on macOS, a private window
of its own elsewhere) on the join's link with `&app=TICKET.NONCE`. The
page hands the ticket and nonce to `/auth/github`, which:

1. checks the nonce against the ticket's hash;
2. always asks GitHub to show its account picker;
3. marks the session its callback makes as signed in for that ticket,
   once.

Only that session hears `auto: true` and the join from
`GET /api/app-login/{id}`. A browser signed in before, a wrong or missing
nonce, a ticket that didn't ask for it, or a control from before all get
the prompts as always. The join's secret never goes to control: the page
sends `/auth/github` the code alone, as `signInNext` does (#760).

What this doesn't stop is a program on the person's own computer. It can
run the same flow: ask for a ticket, keep its own nonce and open a sheet.
In its way is a person's click: GitHub's account picker, and macOS's "…
wants to use … to sign in" over the sheet, as the Allow prompt is for a
browser.

**Adding a passkey** (`passkey.rs`) takes more than a session, since
attestation is `none` and a passkey made in software can claim to verify
anyone. Never from the desktop app's window (`sessions.via = app`), and:

- an account with a passkey confirms the new one with one of its own,
  with user verification, over the new passkey's event in the account's
  passkey log (SHA-256 of its body, `arugula passkey log v1`: the account,
  the new passkey's id, key and AAGUID, DK3), which keeps the assertion as
  the event's proof. That's all it takes (DK11, #470, aru-126): no device
  signs, so it doesn't matter which device the page is or which devices
  approved it. The cost, accepted: a stolen session and a stolen synced
  passkey together can add another passkey;
- an account with none: the session is a GitHub sign-in from the last
  ten minutes. Its browsers and phones no longer sign for it (#2306,
  ahead of device keys going, #1007); a device's signature a page from
  before sends (`arugula add passkey device v1`) is ignored, and passkeys
  added that way earlier stay in the log `by device <id>`. That's
  enough only for an account that never had a passkey (its passkey log is
  empty; for an account made before the log began, also no passkey
  sign-in on record), or once a reset (the passkey reset below, or
  aru-119's device reset) was done since it last had one: GitHub's is
  then logged `by reset` (DK10, #393; aru-119, aru-126). Otherwise control
  refuses with `reason: "reset"` ("start a passkey reset"). When the
  sign-in is older (`reason: "reauth"`), the page sends the person through
  GitHub again first, with `prompt=select_account` so GitHub asks rather than
  redirecting by itself. A code that comes back to a browser that didn't
  start that sign-in is still exchanged, and its token revoked, so it
  signs nobody in anywhere;
- every device of the account gets a push ("A passkey was added to your
  account") naming how the session signed in and its User-Agent (what a
  session says its device is is a claim), and the passkey keeps the
  request's User-Agent and which session it was.

**Removing a passkey takes another** (DK10, #393, aru-126). A session
alone can't, or someone holding the GitHub account (or a stolen session)
could remove every passkey, add their own as a "first" one, and approve.
`POST /api/me/passkeys/{id}/remove/start` makes the removal's event in the
account's passkey log and answers `webauthn.get` options: its challenge
is SHA-256 of that event's body, `allowCredentials` the account's other
passkeys. One of them signs it, with user verification, and
`POST /api/me/passkeys/{id}/remove {assertion}` checks it against the log
and appends the event with the assertion as its proof (`by passkey`), so
anyone can check the removal later. Without an assertion it's 403
`remove_with_passkey` ("use another of your passkeys to remove this
one, or, if you've lost them, start a passkey reset"); a passkey can't
sign its own removal. The last passkey can't be removed at all, as
there's no other to sign: 409 `last_passkey` ("add another passkey
first, or start a passkey reset"), and the page disables its Remove and
says why. Never from the desktop app's window. Besides deleting the account, only a
reset drops passkeys without another's say-so, every one of them `by reset` (for an
account with GitHub linked; passkeys that are its only way in stay):

- **The passkey reset** (aru-119 as amended, `reset.rs`), for passkeys
  lost while devices are in use. `POST /api/me/passkeys/reset` starts it
  from a GitHub sign-in from the last ten minutes, whether or not a device
  was used lately; every device and the account's email are told. After
  48 hours the next read (`GET /api/me/passkeys/reset`, the passkeys list,
  or starting to add one) removes every passkey; devices, machines and
  recovery codes stay. `POST /api/me/passkeys/reset/cancel` stops it: the
  sign-in that started it, a device or recovery code the account trusts
  signing `arugula passkey reset cancel v1\n<account>\n<started_at>`, or
  any working passkey of the account asserting over SHA-256 of that text
  (the status read gives the options). At most one done a week, three
  started a day, and none for 7 days after a device, recovery code or
  passkey cancelled a reset of either kind (409 `cancelled_recently`). It
  needs a verified address that hasn't changed in 48 hours (409 `no_email`
  or `email_changed`, pointing to support); its start waits for the
  warning email to be taken, and isn't recorded if it isn't (503
  `email_failed`). A cancel after it's due, or in the day after it finished, is 409
  `already_done`. The page offers it under Passkeys, and *Devices and
  machines* shows one waiting, with a cancel this device signs.
- **aru-119's device reset**, which removes the passkeys with the devices
  only when its start's warning reached such an address
  (`reset_requests.with_passkeys`); any working passkey cancels it too
  (over SHA-256 of `arugula reset cancel v1…`).

Reset emails, and the one an account's old address gets when the address
is replaced or removed, are outside the daily mail limit.

**The passkey log** (DK3, aru-126, `db/passkey_log.rs`). Every passkey
added to or removed from an account is an event in the account's passkey
log: its credential id, public key, RP, its authenticator's AAGUID, when,
and what let it happen (`by`: another passkey, whose assertion over the
event is kept as its proof; or what control vouches for: `signup`,
`github`, `device <id>`, `session` for a removal by a signed-in page
before DK10, `reset`, `deleted` when the account goes, and `backfill <ms>` for passkeys
from before the log, whose RP may name each of control's sites, since
which one wasn't kept). Each event hashes the one before, as
`deploy_events` do (aru-103); triggers refuse an update, a delete or an
event out of order, and the log outlives its account. Anyone may read it
(`GET /api/accounts/{id}/passkeys/log`), and anyone checks a passkey's
assertion against it with `arugula_e2e::passkey::verify` (the page's copy
is `web/src/shell/e2e/passkey.ts`; `contract/examples/logic/passkey/` pins
both): control's own sign-ins, the platform for a deploy's approval, and
anyone checking a stored one later. A backfilled log says nothing of
passkeys removed before it began (`began`).

Linking GitHub adds a way to sign in the same way, so it is never from the
desktop app's window either (`github_link::start` answers 403 to a
`via = app` session, #235): link it in a browser or on a phone.

Sessions made before `via` that look like the app's window (they said
they're one of its devices, or their User-Agent names it) are marked
`app` when the column comes.

**What old app windows approved is grandfathered.** Before #1343 the
desktop app's window enrolled as a `browser` device it named ("Arugula app
on …", "illogical app"), and it approved browsers. A browser or a phone
such a window approved counts again wherever control checks "a browser all
the way back" (signing for a passkey, approving a browser or recovery
codes, removing a browser, raising a team's owner or editor), when control stored and approved
both rows before #1343 shipped: before `2026-10-22T20:18:00Z`
(`legacy_app::APP_KIND_SHIPPED_MS`, when the v0.59.0 release run's
`control` job finished, rounded down). The window then counts as the link
just above that browser in the chain, and nowhere else: never as the
device that signs, never above what it certifies now or a recovery code it
made. "Before" is control's own record, not the certificates' `created`
(their signer's claim, which a stolen key could backdate):
`devices.created`, control's clock when the row was first stored (kept
when the same device is put again), and `devices.approved_at`, its clock
when the row became approved (so a window that asked before and was
approved after doesn't count). Removing the window or the browser later
doesn't change that, as a removed device's past approvals stand on any
chain; the device that signs must still be one the account trusts now,
and a removed device approves nothing new. Rows approved before `approved_at` came
have none; after the cutoff those were approved under #1343's rule, which
refused a window approving a browser. The platform never asks for the
list (DK8, #389); a hosted box pins the first list control sends (`Enrollment::legacy_app_children`), and each
later refresh only shrinks it, never adds; a box that has none counts no
window. A box checks a v1 standing grant (and a device's revoke, M253)
against the list it pinned, as the hub did. (A deploy's approval, DK4, and a
v2 standing grant and its revoke, DK6, it checks against the passkey logs
and origins it pinned instead.) The page gets it from `GET /api/devices` (`legacy_app_children`)
to show what control will take (Approve, recovery codes, standing grants).
Daemons' and pages' own checks of team papers keep #1343's rule.

Every WebAuthn ceremony is refused from inside another site's frame
(`crossOrigin`, `topOrigin`).

## Chat

Since M122 (S41, #978), chat is control's, in plain text: this is the
place control stores what people write. A team's channels and DMs, the threads
about a pane or a session, and since step 6 (#1263) a project's native
issues and the threads on objects, live in control's database with their
read marks and a full-text index, so people talk while every machine
sleeps, and control pushes and searches them itself.

- **What enters control:** what people type, and the lines they choose to
  quote from a pane (the page reads the pane, and the person picks the
  lines). Nothing else of the pane is stored: its output, input and
  scrollback pass through the relay, which keeps none of them. Also what
  people attach (files and images, up to 100 MB each, their bytes in a
  bucket of control's that only the platform reads: Arugula #125), the
  emoji they react with, a channel's topic and pins, and their sidebar,
  notification settings, keywords, saved messages and when their pages were
  last open: tables below say which is which. Control reads all of it.
- **What control fetches from outside** (#108, #112), the only fetches chat
  makes from the web, from the platform process and never from a reader's
  browser: the Open Graph page and image of a web link in a message (public
  addresses only, refused at each redirect; a team's owner can turn it off,
  and an author can hide one message's), cached by address for a day; and an
  account's public GitHub picture, by login (`github.com/<login>.png`),
  cached a day. Readers load both from control, so neither the site nor
  GitHub sees them, and control's CSP stays closed to both. The site does
  see control's address and the link, as for any fetch. A link to an
  object of control's own is read from its tables, as the reader, and
  leaves no trace but the message.
- **Who reads a pane's thread:** whom its machine says, kept by control
  (`POST /api/daemon/chat/readers`), and never anyone control wouldn't route
  to the machine anyway. A pane chip opens only for someone who may reach
  the machine; the quote is shown either way.
- **Native issues (M194):** a project's own issues, numbered per project:
  title, body, labels, assignees, state and timeline, in plain text, and
  searched by control. An issue's comments are its thread's messages. The
  project's members read them (a personal project's owner, a team's
  roster); owners and editors open, edit and close them, and viewers read
  and comment. Anyone who reads a project exports its issues as JSON or
  Markdown.
- **Project Docs (aru-118):** a project's own Docs, a title and sections
  of Markdown, in plain text on the platform, like its issues: control
  reads them. Unlike a machine's Doc and its share link (#1064), which stay
  on the machine and reach control only encrypted, a project Doc never was
  on a machine. The project's members read them; owners and editors make,
  write and delete them, viewers read. An agent session on a Cloud workspace
  makes them with its asker's rights and writes only its own. Nothing
  shares one outside its project; its owner can move one of their own to a
  team project they write in (*Move to <team>*), and it is that project's
  Doc from then on.
- **Threads on objects (M196):** a room on one object, in the object's
  project: a native issue, or a linked repo's mirrored PR or issue. Those
  who read the object read its thread (for a private repo's item, only
  those GitHub says may read the repo).
- **Text agents write (M197):** an agent reads or writes only under a grant
  on its machine (`threads.read`, `threads.post`, `issues.write`,
  `sessions.start`, `sessions.reply`), off
  until the machine's owner gives it over a project or their own DMs, and
  only over what the owner reads. Control checks it on every call, so a
  revoked grant refuses the next one. What an agent writes is stored with
  the owner as its author and the machine named, and is always shown as
  "<owner>'s agent on <machine>". Every room a grant reaches says whose
  agents can read it. Nothing wakes an agent: it reads its mentions over
  MCP, and its machine keeps no copy of the thread.
- **Live:** `GET /api/chat/live`, Server-Sent Events over HTTP with the
  session cookie, not the relay: chat isn't relay traffic, and works with no
  machine up.
- **When a roster changes:** chat is control's platform process (M138), and
  learns who is in which team, which machine is whose, who may reach it and
  which flags are on from the hub, keeping the answers until the hub's
  change feed names them, for as long as it reads the feed. A roster, lock,
  machine, share or flag change reaches who sees what within a feed tick
  plus a cache tick (1 s + 10 s: 11 s at most, about a second in practice,
  and 2 s at most while the feed is read, `arugula_platform::cache`). If
  the feed can't be read for 2 s the platform drops what it kept, and
  until it can, keeps nothing past 10 s; billing's meters, which the feed
  doesn't cover, are kept 10 s at most. A call after a write reads it at
  once: the hub passes each call on with its newest change, and the
  platform reads the feed first when it's behind; and an absence (no
  team, no such machine) is never kept.
  Grants, projects, billing and Cloud read the hub through the same cache,
  so a warm request makes no hub call; a refusal asks the hub again first,
  so a machine that just joined isn't refused. Deleting an account reaches
  it at once.
- **Kept until deleted** (S41 decision 6): an author or an owner deletes a
  message; deleting an account deletes its DMs (a group DM still with two
  others goes on) and its machines' threads and blanks its messages elsewhere (issue comments and its agents' posts
  included); a disbanded team's rooms go with it. Deleting a message deletes its files,
  reactions and pin; a room's go with the room. Nobody deletes a single
  issue: a project's issues and their threads go when the project does
  (with its account, or its disbanded team). The issues an account opened
  in a project that stays keep their text, naming no author. A project
  Doc goes when an owner or editor deletes it, or with its project; one
  an account made in a project that stays keeps its text, naming no maker.
  Litestream's copies age out with the rest of control's backups.

## What control stores

<!-- Written by `just control-tables` from crates/control/tables.toml. Edit that, not this. -->

Control's database has 225 tables in two planes ("Two planes, two trust rules"):

- **The machine plane** (55 tables) is what control needs to decide who reaches a machine and to route to it: ids, names, addresses, public keys and signed statements. What moves between a client and a machine passes through control's relay, which can read it and is built to keep none of it ([What control can do to your machines](#what-control-can-do-to-your-machines)).
- **The platform plane** (170 tables) is what has to exist while every machine is asleep: billing and usage, chat and the threads on objects, Shared Docs, Cloud workspaces, linked repos' PRs and issues, and projects' native issues, runs and deploys. Control reads most of it, and says so here.

Every table is listed in `crates/control/tables.toml`, and a test fails when one isn't. **Holds** is what's in it: metadata (ids, names, addresses, times, counts, public keys, signed statements), ciphertext (encrypted to keys control never holds), or plaintext (what people or their agents wrote, or a secret control can read). **Gone with the account** is what deleting an account does to its rows.

### The machine plane

| Table | Holds | What | Gone with the account | Also seen by |
|---|---|---|---|---|
| `accounts` | metadata | An account: its id, its root device, its display name, and its answer about page telemetry. | yes | PostHog |
| `identities` | metadata | A sign-in identity: the provider, its id for the person, and their login. | yes | GitHub |
| `sessions` | metadata | A sign-in session: a hash of its token, the browser's User-Agent, its device, how it signed in (GitHub, a passkey, or the desktop app's hand-over), when it ends; for a CLI's, the machine it signed in on and until when it reaches other machines fully. | yes |  |
| `app_sessions` | metadata | A session on the platform page's host (app.arugula.io, M152): a hash of its token, its account, the hub session it was made from (it ends when that one does), when it ends. | yes |  |
| `issuer_clients` | metadata | A product that may ask the hub who someone is (M228): its id, its kind (oidc, or a hud box), its name, the exact addresses a sign-in may go back to, and a hud box's platform project (M237). Registered by an operator. | nothing of one |  |
| `issuer_tokens` | metadata | An access token the issuer handed a product (M228): a hash of it, its account and the client it was issued to (no other client may use it), the hub session it was made from (it ends when that one does), when it ends. | yes |  |
| `issuer_client_secrets` | metadata | A client's secret (M229, M237): a hash of it, which client it is, when it was made. A product calls the link API with it; a bound hud box, its roster and review threads. | nothing of one |  |
| `account_links` | metadata | A product's user linked to a platform account (M229): the client, the product's own id for its user and the name it gives them, the account, the numeric GitHub id both had, when. | yes |  |
| `account_link_events` | metadata | The audit of account links (M229): a link made, renamed, ended (with the consent) or imported from a product's backup by an operator (M232), the client and product user, the account, by the product, the person or an operator, when. Kept a year. | yes |  |
| `issuer_grants` | metadata | A person's yes on the consent screen (M229): the account, the product's client, when. Kept until they unlink the product. | yes |  |
| `account_link_tombstones` | metadata | When an account last unlinked a product (M229): the client, the account, when. An assertion issued until then never links. Kept a day, far past any assertion's life. | yes |  |
| `link_alerts` | metadata | The ops counter of bulk link calls (M229): per product's client and kind (unlinks, lookups), how many went over the alert line, and when last. | nothing of one |  |
| `passkeys` | metadata | A passkey's public key, its sign count, what keeps it, the browser that added it (its User-Agent, the device its sign-in said it is, and that sign-in), whether it gives PRF, and the device its PRF keys are, once a browser holding it said (#641). | yes |  |
| `passkey_before_log` | metadata | Accounts made before the passkey log began that signed in with a passkey then (DK10, #393): noted from the sessions still on record as the hub starts and before it prunes them, so an account whose passkeys were removed before the log still counts as having had one. The account and when it was noted. | yes |  |
| `account_resets` | **plaintext** | An account's devices reset (aru-119): when, who ran it, the reason support wrote, and the certificates and revocations it archived. | yes |  |
| `reset_requests` | metadata | A reset its person asked for (aru-119, #1582): of the account's devices, or (DK10, #393) of its passkeys alone (`kind`); whether a device reset takes the passkeys too (`with_passkeys`: its warning reached a settled verified address); when it started and is due, the sign-in that started it (its token's hash), and whether it was cancelled (by which device or passkey) or done. | yes |  |
| `account_emails` | **plaintext** | An account's email address for security notices (#1609): GitHub's primary verified one, or one typed and verified by a link, and when. | yes | The email provider |
| `email_tokens` | **plaintext** | A typed address waiting for its verify link (#1609): the link's token by its hash, the address, and when it expires (a day). | yes | The email provider |
| `email_sends` | metadata | That control emailed an account (#1609): which kind of notice and when, never its body, and whether it counts toward the daily limit (a reset's, or a changed address's, doesn't: DK10). Kept 90 days, for the daily limit. | yes |  |
| `joins` | metadata | A machine asking to join: its certificate, a hash of its poll token, its addresses, the approval. | yes |  |
| `join_tokens` | metadata | A one-time join token (aru-141): a hash of the token, the account and team it joins a machine to, when it runs out, and the machine that used it. | yes |  |
| `machine_removals` | metadata | A machine its account removed without a device's signature (aru-141): its id, the account and when, so its key never joins again. | yes |  |
| `native_devices` | metadata | Which browser-kind devices paired by code as native apps, which are told their pairing ended (aru-131, #2310). | yes |  |
| `daemons` | metadata | The directory: a joined machine's id, name, addresses, team and whether it's the team's own (Arugula #1182), last seen, and the version, OS and arch it runs; for one that joined with a token or in one click (aru-141), its public keys. | yes | PostHog |
| `daemon_access` | metadata | The accounts a machine says it lets in, for routing (the machine checks for itself). | yes |  |
| `daemon_agent_access` | metadata | The accounts whose machines a machine lets in for its agents, for routing. | yes |  |
| `daemon_offers` | metadata | A machine shared with an account that hasn't said yes yet. | yes |  |
| `daemon_offer_pushes` | metadata | When an account was last pushed about a shared machine. | yes |  |
| `share_answers` | metadata | An account's yes or no to a machine shared with it. | yes |  |
| `daemon_links` | metadata | Until when a machine has a live share link, so control routes link guests to it. | yes |  |
| `project_delegations` | metadata | A project delegation (M178): an owner's device's signed word that control may enroll hosted machines into the project, the account that sent it, and the signed revocation that ended it. | yes: its own project's and its disbanded teams' go, and every one it signed. |  |
| `hosted_enrollments` | metadata | A one-time hosted enrollment (M178): a hash of its ticket or the box's sandbox id, the project, workspace and delegation, when it runs out and when it was used. | yes |  |
| `hosted_machines` | metadata | A hosted machine (M178): its certificate (public keys, project, workspace, delegation, signed with control's hosted key), when it was last seen and removed. Its `urls` column is never read: a hosted machine is reached only through the relay. | yes |  |
| `push_subs` | metadata | A device's push subscription (signed by its device key, if it subscribed before #2307): the push service's endpoint and the keys pushes are encrypted to. The desktop app's is at control's own live endpoint, with the hash of the token it listens with and when it last did. With each, for its person's list of devices: the user agent that subscribed it, when, when a push last reached it, and whether they turned it off. | yes |  |
| `push_prefs` | metadata | Which kinds of push an account turned off: chat, its machines, or its projects. | yes |  |
| `account_prefs` | metadata | An account's small preferences for its pages, as the page names them: which hints it has seen, whether tips are on, the last version What's new showed. | yes |  |
| `settings` | **plaintext** | Control's own VAPID key pair, which signs the pushes it sends, its hosted key (M178), which signs the hosted machines enrolled under a project's delegation, which one-time data steps it has taken, and when it last said how many feedback sends were held (#1218). | nothing of one |  |
| `notices` | metadata | A notice for an account with no push, made from names control holds ("Ada left Acme"). | yes |  |
| `labs_flags` | metadata | The Labs flags an account or a team turned on for its machines. | yes: a team's go when the team does. | PostHog |
| `teams` | metadata | A team: its id, name, founder and founder's root, whether it's locked, and the latest lock an owner signed. | partly: the teams it founded, or that nobody else is left in, go with it; the rest stay. | PostHog |
| `rosters` | metadata | A team's signed roster, every version: who's in it and their roles. | partly: a disbanded team's go; in a team that stays, it's in the signed roster until an owner signs a new one. |  |
| `invites` | metadata | An Ask me first invite: a hash of its code, the team, the role, its expiry, the owner's signed invite. | yes |  |
| `presigned_invites` | metadata | A one-time invite an owner's device signed, waiting to be used. | yes |  |
| `team_requests` | metadata | Someone asking to join a team: their account, root, name, the role, the invite and its proof. | yes |  |
| `team_person_invites` | metadata | An invite to one person by GitHub login or email address: the team, the role, the account, login or address it's for, who made it and its expiry. | yes |  |
| `daemon_watches` | metadata | A machine that checks a team's rosters because a session was shared with it. | yes |  |
| `retained_certs` | metadata | The frozen certificates and revocations of every account that had devices (Arugula #2310): what devices and revocations held when they went, never added to, for daemons to check teams' signed history and what an account's devices signed. | kept: made once, at the startup that dropped the device tables. Deleting the account deletes its row, unless a team that stays has its signatures: then it stays, gone once no such team is left. |  |
| `retained_for` | metadata | Which teams a deleted account's frozen certificates are kept for. | kept: as retained_certs. |  |
| `gone_daemons` | metadata | A hash of each machine of a deleted account, so one asking again is told why. | kept: made when the account goes: a hash of the machine's id and when, nothing of the account. |  |
| `hub_changes` | metadata | The hub's outbox for the platform (#1153): a change to an account's name, a revoked device, a roster or a lock, a machine joining, moving, leaving or being shared, or a Labs flag, by kind, the id it's about and when. Kept a week, and at most the newest 100,000. | yes: every change naming the account, its devices, its machines and the teams it disbands goes, and its deletion is one change that names nobody. |  |
| `maintenance` | metadata | The maintenance switch (M141): one row while it's on, with the seconds Retry-After says, whether the in-process platform's background work is held, and since when. Set by the operator with `arugula-control maintenance`. | nothing of one |  |
| `switches` | metadata | The launch switches for everyone (#531): one row per switch the operator set with `arugula-control switches` (sign-ups paused and what they're told, who may make new hosted boxes, a cap's default), with its value and when it was set. | nothing of one |  |
| `account_switches` | metadata | An account's launch switches (#531): let in from the waitlist (and by whom), on the waitlist since, suspended (by whom and why, as the operator wrote it), and caps of its own, each with when it was set. | yes |  |
| `untold_deletions` | metadata | Accounts the hub deleted that the platform hasn't confirmed erasing yet (M140): the account id, its machines' ids, the teams it disbanded, and when. Written in the deletion's transaction, told again every 30 seconds until the platform takes it. | kept: only until the platform confirms it erased its part, usually at once; then the row goes. |  |
| `untold_hosted_removals` | metadata | Hosted machines an owner removed, or that went with a deleted account, that the platform hasn't been told of yet (Arugula #744): the machine's id, its workspace's id, and when. Written in the removal's transaction, told at once and again every 30 seconds until the platform takes it, which fails the workspace and ends its runs and sessions. | kept: only until the platform takes it, usually at once; then the row goes. It names a machine and a workspace, not the account. |  |

### The platform plane

| Table | Holds | What | Why it exists while machines sleep | Gone with the account | Also seen by |
|---|---|---|---|---|---|
| `passkey_log` | metadata | An account's passkey log (DK3, aru-126): each passkey added or removed, with its credential id, public key, RP, its authenticator's AAGUID, when, what let it happen (another passkey's assertion, kept as its proof; a sign-up, a fresh GitHub sign-in, a device, a signed-in page, a reset, the account's deletion, or the backfill of passkeys from before the log) and the hash of the event before. Append-only (triggers refuse an update or a delete), and public: GET /api/accounts/{id}/passkeys/log. | A deploy's approval is a passkey's assertion, and the platform, a box or anyone else checks a stored one against this log, with every machine asleep. | kept: approvals the account made stay checkable after it goes: its passkeys' removal is logged (by `deleted`), and the log, the account's id in it, is kept for good, as deploy_events are. |  |
| `call_usage` | metadata | A voice call participant's stay (Arugula #1920, aru-146), from LiveKit's signed webhook: its event's id, the zone that pays for it (a team's id, or for a person's own zone, their account's id), the month, how many seconds it lasted, and when it ended. Nothing of what was said. | Calls run in LiveKit with every machine asleep, and a zone's monthly minutes are checked before each call's token. | yes: kept for the current and previous calendar month (UTC), and older months' rows are deleted hourly (Arugula #2345): only the current month's minutes are checked, and calls aren't billed. A person's own zone's rows go with them sooner, and a team's with the account that disbanded it. | LiveKit |
| `call_workers` | metadata | A voice call's transcriber (Arugula #1922, aru-146): the chat room, the lease's id, the machine whose worker transcribes the call and its account, when it started, whether transcription is paused, by whom and since when, and the character on the call, if any (Arugula #2002): its worker's machine is the one running that character's session, and it speaks as it; until it's on, where that machine said its join was (warming, building or starting, Arugula #2303). Nothing of what was said: the transcript is the room's posts. | A call runs in LiveKit with every machine asleep but the transcriber's, and each person's token says whether the call is transcribed. | yes: a machine's leases go with its account, and a call's with its room. | LiveKit |
| `call_summaries` | metadata | A room's last ended voice call (Arugula #1923): its first and last transcript posts, the ticket its summary may be posted with, the machine that ticket went to and when, and the summary's post once it's made. Nothing of what was said: the summary is the room's post. | The next call's summary starts where this one's ended, whichever machines are up. | yes: a room's go with it, and a machine's tickets with its account. |  |
| `call_people` | metadata | Who's on each room's voice call now (Arugula #2016), from LiveKit's signed webhook: one row per join (a tab or device), with the chat room, the join's LiveKit identity and room, whose it is (an account or a character; never a transcriber), and when it joined and left. A room's `call.people` and `call.characters` are its joins not left, each once. Nothing of what was said. | Calls run in LiveKit with every machine asleep, and a room shows who's on its call before you join. | yes: an account's joins and its characters' go with it, and a room's with the room. A left join goes an hour on, and all of a call's when LiveKit's room finishes. | LiveKit |
| `call_items` | metadata | Each voice call's item in its room (Arugula #2219): the chat room and the number of the message Arugula posted when someone joined a call nobody was on, when the call started and ended, and its summary's post once there is one. What the call posts (its transcript, its talker's posts, its summary) goes in that message's thread. Nothing of what was said: those are the room's posts. | Calls run in LiveKit with every machine asleep, and a room shows its calls, on or ended, whichever machines are up. | nothing of one: a room's go with it. | LiveKit |
| `call_item_people` | metadata | Who was on each voice call (Arugula #2219): the call's item (its room and message), an account or a character, and when they first joined. A call's item names them. Nothing of what was said. | A call's item says who was on it, whichever machines are up. | yes: an account's rows and its characters' go with it, and a room's with the room. | LiveKit |
| `guided_sessions` | **plaintext** | A guided session on a room's voice call (Arugula #2240): a script someone runs through out loud, such as a user-acceptance checklist or an interview guide. Its room and project, its title, the Doc section its steps came from, the steps themselves (what to do, what you should see, what's a snag), each one's state, the current step, when it started and ended, who runs it (a person's chief of staff or a board's lead), the issue and board its findings go to, the screen recording made with it (its machine and path), who started it, the earlier guided session it's the next run of, the card its end raised (Arugula #2243), and its rev. | A guided session runs on a call with the talker's machine liable to restart: control keeps it, so nothing of it is lost. | partly: a room's go with it. The rest stay: who started one, and an account's chief of staff running one, lose the account's id and name. |  |
| `guided_entries` | **plaintext** | A guided session's log (Arugula #2240), oldest first and never rewritten: each move and what was said with it (a snag's words, a note, a question, an answer), its time, its step, who made it (a person, a machine's agent as its owner's, or a call's talker as its character, with their name), who said it on the call when a talker heard it (an account or a character that joined the call, or a guest's join, with their name; Arugula #2258), and the key the move was made with. Each entry is deleted once it's older than the days its room's owner keeps what's said on calls (`call_transcript_days`: 90 unless the owner changes it, Arugula #2344); the session's steps and states, and the card it raised, stay, but a guest's name comes off what they said on the card and on an issue filed from it (Arugula #2342). | As guided_sessions: the log is what a guided session found, read again after any restart. | partly: a room's go with it. The rest stay, by nobody: an account's id and name, and its characters', come off what they said and what they were heard to say. |  |
| `billing` | metadata | Who pays: Stripe's customer and subscription ids, the seat item, the status. | A plan holds with every machine off, and Stripe's webhooks come whenever. | yes: a team's go when the team does. An account with a paid plan cancels it before it can be deleted. | PostHog, Stripe |
| `reported` | metadata | How many hosted sandbox minutes have gone to Stripe. | Minutes are reported hourly, whether or not anyone's machine is up. | yes | Stripe |
| `third_party_erasures` | metadata | Deletes a deleted account owes Stripe and PostHog (Arugula #1204): a Stripe customer's id (the account's, and its disbanded teams'), or the account's id as PostHog's distinct id, with when it was queued, when it's next tried, how many tries failed and the last error. Queued in the platform's erasure of the account; a worker sends each (PostHog's two minutes on, after the hub's last events) and retries a failure, at most six hours apart. | The deletes are owed whether or not any machine is up, and a service that's down is tried again later. | kept: made when the account goes, and only until Stripe or PostHog takes the delete, usually within minutes; then the row goes. | PostHog, Stripe |
| `usage` | metadata | Bytes relayed per account per day, for the free plan's monthly allowance. | The month's allowance counts across every machine's sleeps. | yes |  |
| `product_feedback` | **plaintext** | Feedback sent to Arugula (#1214): a bug, something missing, an idea or praise, as a person or their agent wrote it (kind, title and body, with whatever looked like a credential replaced by [redacted]), the agent's name and model, the version, platform, onboarding step, page route and last failed tool call it came with, whether its sender may be contacted, and who sent it: an account, a machine and its account, or an install id with no account. Its state (accepted, held or refused, and why), the issue made from it (#1218), and how many tries making that issue took and the last one's error. | Feedback is read, answered and made into issues with every machine asleep, and an install with no account has no machine here at all. | yes |  |
| `feedback_ip_sends` | metadata | One row per anonymous feedback send (#1816): an HMAC of its client network (a /24, or an IPv6 /64) under its hour's key, which is made from a secret this database never holds (ARUGULA_CONTROL_FEEDBACK_IP_SECRET), never an address, and when, to count a network's sends an hour and a day across restarts. Each goes once it's a day old, within the hour. | Anonymous feedback comes from installs with no machine here. | nothing of one |  |
| `chat_rooms` | **plaintext** | A chat room: a team's channel and its name, a DM, the thread on a pane or a session, or the thread on an object in its project (M196): a native issue (its comments), or a mirrored PR or issue, named by the object's id. A staff room is a DM of one person and their own agents in a project (Arugula #1275), with the machine and name of the session that leads it. | People talk with every machine asleep. | partly: its DMs, the threads on its machines and its archives go, and the rooms of teams and projects that go with it; it's taken off the rest. |  |
| `chat_members` | metadata | A DM's two people, and an archive's readers. | People talk with every machine asleep. | yes |  |
| `chat_messages` | **plaintext** | A chat message, in plain text (a native issue's comments are its thread's messages), with the lines its author quoted from a pane and who it mentions. One an agent wrote under its machine's threads.post grant (M197) keeps the machine's owner as its author and names the machine, shown as "<owner>'s agent on <machine>"; revoking the grant leaves it labelled. A call's transcript posts (`via: transcript`, Arugula #1922) and its summary (`via: summary`, Arugula #1923, with its decisions, its proposals and who made or dismissed each) are deleted, as any deleted message is, once they're older than the days their room's owner keeps them (`call_transcript_days`, Arugula #1924): 90 unless the owner changes it (Arugula #2344). An agent reading a room may ask control to leave the transcript out (`without_transcript`, Arugula #2128): a call's talker reads the room's other posts in one page, by an index of the posts that aren't transcript. | People talk with every machine asleep. | partly: those in its rooms that go, go; the rest stay blank, with no author and no agent's label, and it's taken out of mentions. |  |
| `chat_fts` | **plaintext** | The full-text index of chat messages and their quotes (SQLite FTS5; on Postgres it's a generated column of chat_messages). | Control searches chat itself, with every machine asleep. | partly: as chat_messages: it's rebuilt from them, and merged when an account goes so blanked words leave it. |  |
| `chat_grant_never` | metadata | A room where a machine's owner said never to let its agents read it, when someone mentioned the machine there (#578). | A later mention there says not granted, and asks no one, with every machine asleep. | yes: names a room and a machine, never a message. Dropped with the room, and with its machine's account. |  |
| `chat_keywords` | **plaintext** | The words a person asked to be notified about as if mentioned (#114). | A message with one of them pushes, with every machine asleep. | yes |  |
| `chat_team_settings` | metadata | What a team's owners decided about its chat: whether @channel and @here are theirs only (#114). | The guard on a post, with every machine asleep. | nothing of one: by team: gone when the team is disbanded. |  |
| `chat_team_prefs` | metadata | A team's chat preferences: whether web links in its rooms get previews (#108). | Previews drawn from it, with every machine asleep. | nothing of one: by team. |  |
| `chat_link_previews` | **plaintext** | What control read of a public web page posted in chat, for its preview (title, description, image), by its address (#108). | A preview drawn once for every reader, not fetched per reader, with every machine asleep. | nothing of one: by address, not by who posted it; pruned once old. |  |
| `chat_preview_hidden` | metadata | The messages whose author took their previews off (#108). | The same message without its preview for everyone, with every machine asleep. | nothing of one: by room and message number. |  |
| `chat_reactions` | **plaintext** | Who reacted to which message with which emoji, and whether their agent did it (#104). | Reactions shown and changed, with every machine asleep. | yes: the account's own reactions, and every reaction on the messages it wrote. |  |
| `chat_mention_status` | metadata | Where each @machine mention in chat got to, one row per machine (#502). No longer written: chat_agent_mentions replaced it (#875); kept for a rollback. | Kept for a rollback to an older build, which reads it. | yes: the status of every mention in the messages it wrote. Names a machine, a session and a message number, never its text. |  |
| `chat_agent_posts` | metadata | Each post in a project's #agents or a board's channel (#1536), by room and number: its tags by id (channel, here, cos, a board's id, and the tag as written), whom it was for as they resolved when it went in (boards' ids and flags), and whom the bus told (each lead's machine and session, workers). Never the message's text. | A post in #agents or a board's channel reaches the leads it's for, and says whom it reached, while the poster's machines sleep. | yes: its room's, and a message the account wrote goes with it. |  |
| `chat_post_keys` | metadata | The key each post was sent with (Arugula #2032), by room and poster (an account, and its machine for an agent's post; `call:transcript` for a call's transcript batches, Arugula #2152), with the message it made: a post sent again with its key after its answer was lost answers that message instead of making another. Kept a day. | A post sent again is answered with the first, while the poster's machines sleep. | yes: its posts' keys and its agents', and its rooms'. |  |
| `chat_agent_mentions` | metadata | Where each @machine or @machine/session mention in chat got to, one row per session named (#875): the session it went to, waiting, offline, or answered by which reply (#502). | A mention's status shown, with every machine asleep. | yes: the status of every mention in the messages it wrote. Names a machine, a session and a message number, never a chat message's text; an agent watch's row (room wch_…, #631) keeps that watch's own message: ids, states, GitHub logins and times. |  |
| `agent_watches` | metadata | Agents' watches (#631): a machine's Claude Code session asked to be woken when a PR merges or closes; live, fired, expired, cancelled or ended, and what it said. | A watch fires from the forge mirror, with every machine asleep, and its message waits for the session. | yes: the PRs (repo and number) each of their agents watched, the session ids, and the messages sent: ids, states, GitHub logins and times. |  |
| `agent_watch_keys` | metadata | Which live agent watch a PR fires (#631), by the linked repo's id and the PR's number. | Read when the forge mirror writes a PR. | yes: the PRs their live watches wait on. |  |
| `chat_avatars` | metadata | A GitHub login's public picture as control fetched it, so readers never load it from GitHub themselves (#112). | Pictures in chat, with every machine asleep. | kept: by GitHub login, not account: a public picture, fetched again after a day. |  |
| `chat_presence` | metadata | When a person's pages were last heard from and last used, whether they chose away or offline (#110). Its `live` column (live presence, #341) is from before live presence was removed: nothing reads or writes it. | Who's around, with every machine asleep. | yes |  |
| `chat_files` | **plaintext** | Files and images posted in chat, bytes included, with their sniffed type and the message they belong to (#107). | A room's files, served to its readers, with every machine asleep. | yes: the account's uploads, and the files on the messages it wrote. |  |
| `chat_upload_tickets` | **plaintext** | Tickets for agents' chat files past a signed body's 1 MiB (Arugula #2416): the SHA-256 of each one-time token (never the token), the account and room it's for, the file's name and size, and when it was made and expires (10 minutes). Used up as its file is sent. | Held the few minutes between an agent's ask and its file's bytes, which the platform takes and keeps itself. | yes: its agents' tickets, and its rooms'; expired ones are swept. |  |
| `chat_topics` | **plaintext** | A channel's topic and description, as its members wrote them (#119). | The room's header, with every machine asleep. | nothing of one: by room: gone with the room. |  |
| `chat_pins` | metadata | Which messages are pinned in a room, by whom and when (#119). | The room's pins, with every machine asleep. | partly: pins of the account's own messages go with them; pins it made of others' messages stay, as the room's. |  |
| `chat_system` | metadata | Which messages are system lines (a topic set, a message pinned) and what they're about (#119). | The room's history, drawn right, with every machine asleep. | nothing of one: by room and message number: gone with the message. |  |
| `chat_sidebars` | metadata | How a person arranges their chat sidebar: starred rooms, their own sections, what is collapsed and how each is sorted. | The same sidebar on every device, with every machine asleep. | yes |  |
| `session_pins` | metadata | The sessions a person pinned, in the order they pinned them: a machine's id and a session's id on it, at most 100. No session's name or contents. | The same pins on every device, with every machine asleep. | yes |  |
| `overview_seen` | metadata | Where a person last looked at a project's Overview: the event log's number it showed them, and when. No event, title or text. | The Overview's briefing line counts what happened since, with every machine asleep. | yes |  |
| `layout_prefs` | metadata | Each person's layout prefs (#1531): which of the Layout sheet's fixed sentences (Docs open as tabs, Previews as tabs) are on. Keys and booleans only. | A person's agents follow their layout when they show something on a board or the Overview, with every machine of theirs asleep. | yes |  |
| `place_layouts` | **plaintext** | Each person's layout of a place (a board, a project's Overview; #1496): its tabs and panes in order, each with its kind, what it shows (a Doc's id, a PR, a run, a machine's pane), its title and last state line, who opened it and whether the person touched it; the default panes they closed or sized; the closed list; and who changed it last. No prompt's text: a prompt pane names the machine's pane and a title the agent gave. | A board or the Overview opens as the person left it, with what their agents put there, and a pane on an asleep machine shows its last state. | yes: a project that goes takes its places' layouts with it. |  |
| `board_grants` | metadata | A board's standing grant for ladder starts (aru-143): the board and its project, the account that gave it, the machine its lead runs on, the machines its issue agents may use, how many at once, when it was made, when it lapses and when it was revoked. | A board's lead asks for a start ticket while the person who gave the grant is away, and control checks the grant before it signs one. | partly: the grants the account gave go, with their starts, and those of projects that go with it. |  |
| `board_grant_starts` | metadata | Each start ticket control signed under a board's grant (aru-143): its id, the grant, the board and project, the machine that asked and the one it starts on, lead or issue agent, the issue, when it was signed, the block it opened once that machine attached it, and when its caller said the start failed before that. | Control counts a grant's running agents against its cap when the lead asks for the next ticket. | partly: those under grants the account gave go, and those of projects that go with it. |  |
| `session_proposals` | **plaintext** | What an agent session asks its asker to approve (Arugula #1278): start a session on an issue (the issue, a prompt, a repo) or stop named sessions, the agent's why, the card's message in their staff room, and once answered, how (approved, denied or failed), by whom, when, what it did and the session it started. A to-do (Arugula #1462) is one: what, why and how in the agent's words, its card, and once answered, done or can't, by whom, when, and the person's note. A dismiss (Arugula #1745) names its person's open board asks, each with the agent's why and what the card says of it (its question, its row's item, its board). Whether its machine said its remote input was off as it was raised (Arugula #1860). A guided session's card (Arugula #2243) is one too: the session's summary and its proposed rows, each in the tester's words with its step and time, and once answered the issue each became. With the clips of its screen recording (Arugula #2244), each by the log entry it's around: its machine, its span in the recording and its chat files' links (the clip and its still are chat files in the staff room), or why there are none. | A person approves their chief of staff's card on their phone with every machine asleep, and the session starts on a cloud workspace. | partly: those that wait on the account go, and those of projects that go with it. Where it only answered, its name goes. |  |
| `chat_reads` | metadata | A person's read mark in a room, and how loud they chose it (all, mentions or nothing; none is their default). | Unread counts and pushes, with every machine asleep. | yes |  |
| `notify_prefs` | metadata | A person's notification settings (#113, #115): their default levels for channels, DMs and followed threads, a snooze, quiet hours by weekday with their time zone, and whether do not disturb covers every push. No message text. | Chat's pushes are decided from it with every machine asleep but the platform's. | yes |  |
| `chat_saved` | metadata | The messages a person saved for later (#116): which room and message number, when, whether it's done, and when to remind them once. Private to them; never the message's text. | Saved lists and reminder pushes come from control alone, with every machine asleep. | yes |  |
| `chat_thread_reads` | metadata | Which reply threads a person follows (#106): the room and the thread's first message, whether they follow it, and how far they have read it. Private to them; never the message's text. | Followed threads and their unread come from control alone, with every machine asleep. | yes |  |
| `chat_events` | metadata | Chat's live events, numbered (M144): a room and a message number that changed, a read mark that moved (and whose), or that who sees what may have changed, and who is typing in a room (#111: a short-lived row, pruned within seconds). Never a message's text. Every machine of the platform sends its open pages the ones after the last it sent, and a page that dropped resumes from them. The newest 10,000 are kept. | Open pages hear of messages, edits and read marks through control alone, with every machine asleep. | partly: its read marks' events lose its name (they stay as nameless markers, so the numbers hold); events about rooms name no one and go with the oldest. |  |
| `event_outbox` | metadata | Events a feature emitted in its own transaction (Arugula #1225), waiting for the relay to move them into the event log (`events`): the same columns as an event's, without its number, so metadata only (ids, states, logins and times, never someone's text). A row stays only until the leader's relay runs, within moments of its commit. | What happened in a project or a chat room is logged whether or not any machine is up. | partly: those naming the account or its machines, as who did it or in their data, go: it acted, was assigned, wrote or asked. |  |
| `events` | metadata | The event log (Arugula #1225), which `watch` reads: what happened in a project, or in a chat room (a DM's or another room's with no project has no project or team: who may read it is the room's readers, Arugula #1229), numbered in the order it committed, with its type and version, the feature that emitted it, its team, project and subject, who did it (when someone did), when, and its data (at most 4 KB of JSON: ids, states, logins and times, never someone's text such as a title, body, comment or message, which emitting refuses, Arugula #1226). A second event with the same key is dropped. Kept 14 days. | Watches and their tails read what happened in a project or a chat room while every machine of the person's is asleep. | partly: those naming the account or its machines, as who did it or in their data, go. The newest event stays, with no actor and empty data, so the next one's number follows it. |  |
| `bus_cursors` | metadata | How far each reader of the event log has read it (Arugula #1228), by the reader's name (`matcher`, the leader's event matcher): the last event's number it's done with, and when it moved. A new leader reads on from it. | The matcher fires watches from the log whether or not the person's machines are up. | nothing of one |  |
| `event_texts` | **plaintext** | What a GitHub event in the log said that the log never carries (Arugula #1236): a failed check's name, link and output, or a review's text and its inline comments' file, line and text, with the reviewer's login and author_association, by the event's key and its repo. Written with the event, and only for one on an agent session's branch; read only by that session's feedback, which sends it to the session's agent fenced as GitHub's. Kept 14 days, as the log keeps events; an unlink or an uninstall purges a repo's within a day. | A session's CI round or review is gathered from the log whether or not its machine is up. | nothing of one | GitHub |
| `event_claims` | metadata | An event in the log a built-in consumer took (Arugula #1236), by the event's key: `feedback`, a failed check or review on a session's own branch, which then starts no trigger rule's run. Kept 14 days, as the log keeps events. | Trigger rules and session feedback read the log whether or not anyone's machines are up. | nothing of one |  |
| `event_failures` | metadata | An event the matcher couldn't match or fire (Arugula #1228): its number and type in the log, what went wrong (naming the watch it failed on by its id, never the event's data), and when. Kept 14 days, as the log keeps events. | The matcher reads on past a bad event whether or not anyone's machines are up; its tail and metrics read these (Arugula #1227). | nothing of one: a watch's id names no one once its watch has gone with the account. |  |
| `chat_readers` | metadata | Who may read the thread on a pane or a session, as its machine last said. | A pane's thread stays readable while its machine sleeps. | partly: its machines' rows go, and it's taken off the rest. |  |
| `chat_webhooks` | metadata | A channel's incoming webhooks (Arugula #963): each one's id, channel, name, who made it and when, when its token in use was made and when it last posted, and the project whose key seals its token. The token is sealed in `project_secrets` (`chat_webhooks/<id>`), never here. Deleting a hook takes its row and its token. | A workflow or a scheduled run posts with the hook's URL whether or not any machine is up. | partly: a hook stays its channel's, and stops naming the account as who made it; one whose project went with the account goes. A channel that goes takes its hooks and their tokens. |  |
| `chat_webhook_posts` | **plaintext** | Each message a channel's webhook posted (Arugula #963): its room and number, the hook, and the name it's shown by (the hook's then, or the post's own `username`). It outlives the hook. | The messages are read with every machine asleep. | nothing of one: names no account. A room that goes takes its rows. |  |
| `doc_links` | metadata | A Shared Doc link: its id, the machine that shared it, its version, size and parts, and how often it opened. | A shared Doc opens while the machine that shared it sleeps. | yes |  |
| `doc_link_parts` | ciphertext | A Shared Doc's snapshot, in parts, encrypted to the key in the link's fragment. | A shared Doc opens while the machine that shared it sleeps. | yes |  |
| `projects` | metadata | A project: its id, the team or account it belongs to, its name, whether it's the default one, the last number it gave a native issue, its issue home (native or GitHub) if someone chose one, and the hosted workspace its agents run on, if someone chose one (M254). | Cloud workspaces, team channels, native issues and secrets belong to one, and they exist with every machine asleep. | partly: its personal project goes, and the default projects of teams that go with it; other teams' stay. |  |
| `team_members` | metadata | Who is in each team as its latest signed roster says: account, role, name. A copy for platform queries, following the hub's change feed; the signed roster stays the authority over machines. Only `team_id` and `account_id` are read, to notice who left; `role`, `name` and `roster_version` are written with each roster and read by nothing (the platform asks the hub for roles and names). | What's shared with a team on the platform (its channels, later its projects) needs its members while every machine is asleep. | yes |  |
| `grants` | metadata | A grant: a subject (a machine, an agent grant token, M230, or a character, Arugula #1903), a power over a scope (an account or a project), who gave it, when, and when and by whom it was revoked (its giver, or an owner of the project it's over, Arugula #683). A machine's grant also keeps when it was last used (noted at most every ten minutes) and, for one live when that began, when its days began to count: one unused for 30 days is revoked by the platform (Arugula #1208). The powers: cloud.drive (its agents drive its owner's Cloud workspaces; given on join), and for its agents in conversations (M197) threads.read, threads.post and issues.write, and over a project's runs (M216) runs.read, runs.start and runs.command, and over its boards boards.read and boards.write, off until its owner gives one over a scope the owner reads. | Control checks it on the Cloud workspace routes and wherever an agent reads or writes threads and issues or starts and reads runs, which work with every other machine asleep. | yes: grants to its machines, over it, or that it gave. |  |
| `agent_tokens` | metadata | An agent grant token (M230): what an agent with no machine shows the platform's MCP endpoint. Its id, the account that minted it (whose agent it is), its name, the SHA-256 of the token (never the token, which is shown once), when it was made, last used (noted at most every ten minutes) and revoked, and, for one live when unused tokens began to be revoked, when its days began to count: one unused for 30 days is revoked (Arugula #1208). Its powers are grants (`subject_kind` agent). Minted only from a browser on the platform page: the browser it came from (its User-Agent). Or carried over from redone by the operator's import (M235, `imported_from`): the hash redone kept, the token never seen. | An agent with no machine calls the platform's MCP endpoint, which finds its token here, with every machine asleep. | yes: the account's tokens go, with the grants it gave them. |  |
| `characters` | metadata | A character (Arugula #1903, aru-145): a named agent its owner keeps, an account or a team, as a principal of its own. Its id, its template (`cos`, the chief of staff, is the first), its owner, its handle (`@cos`), its name, when it was made and removed, the one project it's scoped to, if any: a project that disallows shared characters has its own (Arugula #1915), and the voice its owner picked for it, if any: a voice id such as `kokoro:af_heart`, else its template's (Arugula #2008). What it may do is grants (`subject_kind` character), one per power and project; its zone in a project is the project's owner, never stored. | Nothing reads it yet: chat is to reach a character by its handle, and check its grants (Arugula #1904), with every machine asleep. | yes: the account's characters go, with their rooms and grants, and a disbanded team's. |  |
| `character_rooms` | metadata | A room a character leads (Arugula #1903): the room, the character, the name of its session there as it is (a chief of staff's `Chief of staff · prj_…`), whether it's the character's home in its project's zone, and when it became its. | Nothing reads it yet: chat is to find the session a post in a character's home goes to, with every machine asleep. | yes: its characters' rooms go, and any character's room that goes with the account (its DMs, a disbanded team's rooms). |  |
| `character_credentials` | metadata | A character's credential (Arugula #1910, aru-145): the SHA-256 of a short-lived token minted for a character's session in a zone, the character, the zone, the machine it was minted for and its account, the session's name, when it was minted, when it stops, and when it was revoked; for a call's talker (Arugula #2003), the room whose call it's on. The token itself is never kept. | Control checks it on every call a character's session makes through its machine, which is awake to make it; nothing reads it with every machine asleep. | yes: the credentials its machines were minted and its characters' go. |  |
| `character_claims` | metadata | A character's claim on a piece of work (Arugula #1914, aru-145): the character, the key it claimed (an issue, a PR, a board, a post, as its agent names it), the session holding it and its machine, when it was claimed, and when it lapses. | A character's session claims through its machine, which is awake to make the call; nothing reads it with every machine asleep. | yes: its characters' claims go. |  |
| `character_revokes` | metadata | A project owner's revoke of a character over the project (Arugula #1929): the character, the project, the power (or all of them), who revoked it and when. What it names is never given back by the character's owner's machines' grants. | Read when a person opens their chief of staff's room or gives a machine a power, on the platform page, with every machine asleep. | yes: its characters' revokes go, and its personal projects'; who revoked one is scrubbed. |  |
| `redone_imports` | metadata | What `arugula-platform import redone` carried over (M235): a redone tenant and the project it became, with the account its tokens went to; a redone token's id and the agent grant token it became; an app's name, the environment it became, and the Infisical folder the import vouches for (an app redone had deployed). Ids and times only. A second run finds these and changes nothing. | Agents with no machine call the platform's MCP endpoint with every machine asleep, and the projection checks which apps a project carried over. | partly: the rows naming the account stay without its id: a tombstone, so a token carried over before is never carried over again. Nothing else in them is the account's. |  |
| `secret_projections` | metadata | Each write of a project's secret into the operator's Infisical (M235), or, in a dry run, what would have been written: the project, the app (Infisical's folder), the secret's name, never its value; written, would write, refused or failed, with a line of why; who set it (an account, and its agent token). | Secrets are set and projected by agents with no machine, with every machine asleep. | partly: the account's name comes off the rows it set; those of projects that are gone go. |  |
| `agent_token_calls` | metadata | Every tool call a token's agent made on the platform's MCP endpoint (M230), for its owner: the token, the tool, the project, how it went (ok, refused, failed), a line of what it made or why not, and when. Never an argument's value: a secret's name, never the secret. | Its owner reads what their agent did on the platform page and with the CLI, with every machine asleep. | yes: the account's tokens' calls go with them. |  |
| `planter_imports` | metadata | planter's import (M232): each repo planter's boxes were planted from that the operator's import linked to a project (or found linked there already), by planter's user id (the numeric GitHub id) and the repo's name: GitHub's repo id, the project, the platform account it was imported for, and when. Never updated, so a repo unlinked since is never linked again by the import. | It's the record of a one-off import, read by the import when it's run again, and kept with the repo links it made. | yes: what was imported for the account goes; the repo links stay as linking's own rows do. |  |
| `hub_feed` | metadata | How far the platform has applied the hub's change feed to projects, team members and grants: the last change's number. | A machine's joining or leaving reaches its grant through the feed, whether or not any machine is up. | nothing of one |  |
| `github_webhook_deliveries` | metadata | Each delivery the GitHub App's webhook took: GitHub's delivery id, the event's name and when it came. Plane's deliveries (`plane:<id>`), chant's CI events (`ci:<project>:<event id>`, native #774) and feedback's issues (`feedback:<fbk_ id>`, with the issue's id as its event, Arugula #1218, or none for a deleted account's send that had none, so it's never opened) are kept here too. Kept 7 days, so a redelivery is recognised after a restart. | GitHub's webhooks arrive whether or not any machine is up. | nothing of one | GitHub |
| `scoped_settings` | **plaintext** | The values a layer sets for a setting key (Arugula #891): one row per account's own, team's or project's layer and key, as JSON text, with who last set it and when. The registry in the platform says which keys exist and which layers may set them. | What a project's owner or members set applies to it whether or not any machine is up. | partly: the account's own layer's rows go, with those of a project that went with it and of a team it disbanded. Elsewhere a team's or project's value stays, and stops naming the account as who set it. |  |
| `ci_alerts` | metadata | A project's CI alerts, made with their first key: whether they're on (when the key in use was made, and who made it), whether a red issue assigns the people it mentions, and when the last signed event arrived. Turning them off clears the key's time and keeps the rest. The key is sealed in `project_secrets` (`ci_alerts/key`), never here. | chant's tick posts its events whether or not any machine is up. | partly: a project that went with the account takes its row. Elsewhere the row stays and stops naming the account as who made the key. |  |
| `ci_alert_people` | metadata | Whom a project's new red issue mentions (and assigns), in order: accounts. | They're told when an event arrives, with every machine asleep. | yes |  |
| `ci_alert_greens` | metadata | Each branch's newest green CI alerts were told of in a project: the commit and when chant sent the event. A red, culprit or stale event sent before it changes nothing. | Events arrive with every machine asleep, and are put in order by it. | partly: a project that went with the account takes its rows; others name no account. |  |
| `ci_alert_issues` | metadata | Each red issue CI alerts opened for a project's branch: the issue's id, the commit it went red at, when it was opened and when a green commit (or a person) closed it. A unique index keeps one open row per branch, as the platform's machines take events side by side. | The next event comments on it or closes it, with every machine asleep. | partly: a project that went with the account takes its rows; others name no account. |  |
| `github_installations` | metadata | Where the GitHub App is installed: the installation id, the GitHub user or organization (id, login, type), the permissions it was granted, and when it was suspended or deleted. | Linked repos are read through the installation with every machine asleep. | nothing of one | GitHub |
| `linked_repos` | metadata | A GitHub repo linked to a project: GitHub's repo id, its name, whether it's private, the installation, who linked it and when, whether the project mirrors its content, when it was unlinked and when its rows are purged, and its poller's lease, last backfill and reconcile, failures in a row, where a turn that ran out of pages stopped, and when its last full pass started. | Its PRs and issues are kept current by webhooks and a poller on the platform, and read from it, with every machine asleep. | partly: it stops naming the account as who linked it. Repos linked to its personal project are unlinked, and their rows purged within 24 hours; a team project's stay linked. | GitHub |
| `tracker_connections` | metadata | A Plane project connected to a project: the workspace, Plane's project id and identifier, its name, the negative id its mirrored items stand under, for each kind of agent write (create, comment, edit, state, fields) whether it waits for a person or lands at once and what footer a write carries (#423; the older one-word setting stays, no longer read), whether its epics become boards (#483), whether a merged PR moves the items it names to Done (#852), what the Plane project offers a work item (its states, modules, types and labels) and when that was fetched (#422), when its last webhook delivery arrived (#417), who connected it and when, when it was disconnected and when its rows are purged, and its backfill's lease, last finish, failures in a row and where a turn that ran out of pages stopped. The API key and webhook secret are sealed in `project_secrets`, never here. | Its work items are kept on the platform and read from it, with every machine asleep. | partly: it stops naming the account as who connected it. A connection of a project that went with the account is disconnected, and its rows purged within 24 hours. |  |
| `item_holds` | **plaintext** | Each native issue or Plane item marked Not finished (#841), by project and item id: the reason (what is left), who marked it (an account, and the machine of the agent that did) and when. While a row is here a merged PR doesn't close the ticket. | A merge closes its tickets, or leaves a held one open, whether or not any machine is up. | partly: a project that went with the account takes its holds with it. A hold the account made in a project that stays keeps the account's id as who marked it. |  |
| `session_holds` | **plaintext** | The session that holds each native issue or Plane item (#765), by project and item id: the machine's id, the session's name as its daemon knows it, and when it took the item. One per ticket, set when a session starts an agent on it and cleared when the session lets it go. A closed ticket's hold is ignored. | A board says which session holds a row, and a second session is told it's taken, while the holder's machine is asleep. | partly: a project that went with the account takes its holds with it. A hold in a project that stays names a machine and a session, not an account, and stays until that session lets go. |  |
| `tracker_merge_closes` | metadata | Each Plane item that a merged PR moved to Done, by connection and item number, and when (#852): so a later merge never closes an item a person has moved out of Done since. | A merge closes its items whether or not any machine is up. | partly: a connection of a project that went with the account is disconnected, and its rows go with its purge. |  |
| `tracker_writes` | **plaintext** | An agent's write to a connected Plane project that waits for a person: its connection, its kind (create, comment, close, reopen, edit), the request as JSON without the footer, the machine whose agent asked and the person it acts for, its state (waiting, sent, dropped, failed), the error sentence if it failed, the mirror row it reached and when it was asked and decided. Never a key. | A write waits on a person, not on a machine: the agent's machine may be asleep when it is approved. | partly: the writes made for the account go. Another person's write it approved or dropped stays, without its id as who decided. |  |
| `forge_items` | **plaintext** | A linked repo's PR or issue, or a connected Plane project's work item, without its body: number, kind, state, title, labels, author, assignees, requested reviewers, draft, merge state, head and base, and GitHub's times. | PRs and issues are listed, searched and put in inboxes from here, with every machine asleep. | nothing of one | GitHub |
| `forge_team_members` | **plaintext** | Whether a GitHub login is on a GitHub team (org, slug, login, member/none/unknown, when asked), as the App last read it with Members: read. | A review request sent to a team reaches its members' inboxes from here, with every machine asleep. | nothing of one | GitHub |
| `forge_checks` | metadata | A linked repo's check runs and commit statuses per head commit: name, status, conclusion, link and time. | A PR's checks show, and a failure reaches an inbox, with every machine asleep. | nothing of one | GitHub |
| `forge_branches` | metadata | A linked repo's branch: its head commit as its last push said, and the commit its checks went red on there, with the failures' classes, until they pass again. | A branch going green again after a red (`github.branch.green`) is said once, with every machine asleep. | nothing of one | GitHub |
| `forge_events` | metadata | What happened to a linked repo's PR or issue, as metadata: reviews and their state, review requests, state changes, with who and when. No text. | Inboxes are computed from them with every machine asleep. | nothing of one | GitHub |
| `forge_content` | **plaintext** | A linked repo's PR and issue bodies, comments, reviews' text and review comments (with their file, line and the comment they answer), with author, what GitHub says the author is to the repo (author_association, M256), and times. Only for a repo whose project turned on content mirroring (M166); turning it off deletes them at once, a deleted item's text goes with it, and an unlink or an uninstall purges them within a day. | A project that opted in searches PR text with every machine asleep. | nothing of one | GitHub |
| `drafts` | **plaintext** | A comment, review or new issue for a linked repo, waiting for a person to send it: the project, the person it's for (and the agent and machine that wrote it, if one did), the target, the text, its state, and where it landed once sent. A native issue opened on GitHub, and a comment on one, name the native issue (and the comment) it carries (M205). | A person sends a draft from a phone with every machine asleep. | yes: its drafts, and those in projects that go with it. | GitHub |
| `inbox_items` | metadata | A member's inbox: an item (a linked repo's PR or issue, a native issue, or a run), why it's there (on a linked repo's item: a review requested, failed checks, changes requested, a mention, an assignment, merged or approved and green, a draft waiting, or a mention in its thread; on a native issue: an assignment, or a mention in its body or its thread, M202; on a run: it failed, for whoever started it and the project's owners, M215), and when it came, was seen and was done. A linked repo's item only for members GitHub lets read it; a native issue's only for its project's members. No text: a mention's words stay in its message. | The inbox is computed and pushed by the platform with every machine asleep, and mentions and assignments reach it as they happen. | yes |  |
| `github_token_mints` | metadata | The audit log of every GitHub token the platform minted: installation or user token, the installation and repo, the permissions, who it was for, what for, and when. Never the token. | Tokens are minted for reads, ingest and sends with every machine asleep. | kept: its mints stay in the audit log, naming it, so a token can be traced after the account goes, for as long as the log keeps a mint: a year, pruned hourly. | GitHub |
| `forge_refetch` | metadata | What the forge mirror's poller reads again from GitHub at its repo's next turn (M164): a linked repo's id and an item's kind and number, or a head commit's SHA, that two answers gave in the same second and disagreed on, and when. | Webhooks arrive and the poller runs with every machine asleep, and a row two answers disagreed on is put right within a turn. | nothing of one | GitHub |
| `forge_access` | metadata | What GitHub said about a person's access to a repository (M165): their numeric GitHub id, the repository's name and owner, why not if not, and when it was asked by the database's clock. Kept 10 minutes, so every machine of the platform gives the same answer, to a read of a private repo's items, a daemon's live updates and a hosted box's token. | Private repos' items are read from the platform with every machine asleep, each read checked against the reader's own GitHub access. | kept: an answer names a GitHub id, not an account: it stops being used after 10 minutes, and goes at the next hourly prune. | GitHub |
| `forge_access_drops` | metadata | When a GitHub event last changed who may read a repo (M165): a repository's name, an owner's login or a person's GitHub id, and when, by the database's clock. Every `forge_access` answer asked before it is dropped. | GitHub's webhooks arrive whether or not any machine is up, and a removed collaborator is cut off at once on every machine. | nothing of one | GitHub |
| `issues` | **plaintext** | A project's native issue, in plain text: its number in the project, title, body, state and close reason, who opened it, labels, assignees (accounts), where it was exported to on GitHub, and its times. One an agent opened under its machine's issues.write grant (M197) keeps the machine's owner as its author and names the machine. Its comments are its thread's chat messages. | A project's issues are read, written, searched and put in inboxes by control with every machine asleep, so control reads their text (aru-088). | partly: the issues of projects that go with it go. The rest stay, with their text, naming no author, and it's taken off assignees. An issue made of its feedback (#1218) keeps none of its words or its name: its title and body, the old titles on its timeline and its line in a channel are replaced (#2316). |  |
| `moved_handles` | metadata | What an item was called in the project it moved out of (Arugula #967): its kind (issue, Doc), the old project and its old number or id there, the project it is in now and its id, and when it moved. An old #N, or an old Doc link, finds the item with it. | Old issue numbers and Doc links are read by control (PRs closing issues, boards, links) with every machine asleep. | partly: none of it names an account. A row goes when either of its projects goes. |  |
| `project_splits` | metadata | Each split of a project (Arugula #969): the project the work left and the one it went to, who moved it and when, and a JSON log of every row it moved with what it was before (issues' old numbers), for undo (#970). | A split runs and is undone on the platform, with every machine asleep. | partly: moved_by is the account that moved it. A row goes when either of its projects goes. |  |
| `issues_fts` | **plaintext** | The full-text index of native issues' titles and bodies (SQLite FTS5; on Postgres it's a generated column of issues). | Control searches a project's issues itself, with every machine asleep. | partly: as issues: it's rebuilt from them. |  |
| `issue_events` | **plaintext** | A native issue's timeline: opened, edited, closed, reopened, labelled, assigned, exported, with who (an account, and the machine when its agent did it) and when, and a small detail: an edit's old title (the text that makes it plaintext), a close's reason, the label or assignee, where it was exported to. | An issue's timeline shows with every machine asleep. | partly: those of issues that go, go. The rest stay, naming no actor, and it's taken out of assignment events. |  |
| `issue_github_comments` | metadata | A comment that crossed between a native issue opened on GitHub and its GitHub issue (M205): GitHub's comment id, the native issue, the message in its thread, and which way it went (GitHub's brought in, or a person's sent). No text: the text is the message's, and GitHub's. | A comment on either side reaches the other once, and never comes back, with every machine asleep. | partly: those of issues that go, go. The rest name no person. |  |
| `issue_github_held` | **plaintext** | A GitHub comment on an exported issue (M205) with the same text as one of ours being sent there, held until that send ends (Arugula #585): GitHub's comment id, the native issue, its GitHub login and text. The send's answer names our copy, which is kept out; the rest come into the thread as GitHub's. | A webhook comes once, whichever machine is awake, and a send's answer can come on another of the platform's machines. | partly: those of issues that go, go. A row lives until its send ends, or (a send that never ended) the issue's next webhook or poll after that. |  |
| `platform_jobs` | **plaintext** | The platform's leased background work (M208): one job per workspace, run, deploy or schedule, with its kind, what it was asked, how far it got, its state, its failures in a row and the last one's error, when it's next due, and which machine's lease holds it until when. | Runs, deploys and schedules move on with every machine asleep, and a platform machine that dies mid-step leaves its job to another. | partly: a job goes with what it's for (a project's run, deploy or schedule) when that goes. Schedules use it (M214), and runs and deploys will. |  |
| `runs` | **plaintext** | A project's run (M210): the workspace it runs on, what started it (a schedule, a forge event, or someone by hand: an account, and the machine when its agent did), the S37 operation it runs, its hash and the daemon it names (the only one whose reports move the run), its state (one of S37's eight), the standing grant it may run under, its times, exit code, the chant ledger entry a release run wrote, and what a trigger made it for (a schedule's tick or a rule's event, M214). The operation is in plain text: its command, directory and instruction (S37 decision 6). | Scheduled and event runs start, and their state is shown and checked, with every person's machine asleep. | partly: the runs of projects that go with it go. The rest stay, naming no one who started them. |  |
| `run_specs` | **plaintext** | A project's run specs (M214): a name, the hosted workspace it runs on, and what it runs: a command (its arguments) or an instruction to an agent (and the agent's recipe), and the directory; who made and last changed it, and when. The command and instruction are in plain text, as a run's operation is. | Schedules and event rules start a spec's runs with every person's machine asleep. | partly: the specs of projects that go with it go, with their schedules and rules. The rest stay, naming no one who made or changed them. |  |
| `run_schedules` | metadata | A run spec's schedules (M214): a cron expression and its time zone, whether it's on, its next tick, the tick it last fired for, the run that made and why a tick made none, and who made it. Its job on platform_jobs fires it. | The platform schedules and the hosted workspace executes: a schedule ticks with every person's machine asleep. | partly: those of specs that go, go (with their jobs). The rest stay, naming no one who made them. |  |
| `run_rules` | metadata | A run spec's event rules (M214): a linked repo's event (a PR opened, a check failed, a push), the repo and branch it's on or any, whether it's on, whether it takes events from forks and outside the repo, its hourly cap, and who made it. | A GitHub event starts a spec's run with every person's machine asleep. | partly: those of specs that go, go. The rest stay, naming no one who made them. |  |
| `run_events` | **plaintext** | A run's history, append-only (never changed, and never deleted while its run is there): each change of state, numbered in the run, when, a small detail (the daemon's exit code, control's reason for failing it, the approval an approved run was approved by), and, when the run's daemon reported it, that daemon's id and its signature over the change. | A run's history shows, and is checked, with every machine asleep. | partly: those of runs that go, go. The rest stay as written: they name daemons, not people, and a signature names its signer. |  |
| `run_artifacts` | metadata | What a run left behind: each file's name, size, digest and key in the run-log bucket. The files themselves are in the bucket (M213), not here. | A run's artifacts are listed and fetched with every machine asleep. | partly: those of runs that go, go; their files expire from the bucket. Every row goes after 30 days, as the bucket's files do. | The run-log bucket |
| `run_log_chunks` | metadata | Where a hosted run's log is in the run-log bucket (M213): each chunk's number, its offset and size in the pane's output, its SHA-256 and its key. The log itself is in the bucket, which the platform reads. | A run's log is read on the platform page and by the CLI with every machine asleep. | partly: those of runs that go with their projects, go. Every row goes after 30 days, as the bucket's files do. | The run-log bucket |
| `run_log_trash` | metadata | Keys of files in the run-log bucket whose rows are gone (Arugula #2316): an account's deletion and the run-log sweep forget a run's chunks, artifacts and upload URLs and queue their keys here in the same transaction, with when, the next try, how many tries and the bucket's last answer. A key leaves once the bucket deletes it (or never had it), or when a URL is signed for it again. | The platform deletes the files from the bucket itself, with every machine asleep, and tries again while the bucket refuses. | nothing of one |  |
| `run_upload_urls` | metadata | Each upload URL the platform signed for a hosted run (M213): its key in the run-log bucket, log or artifact, its size, when it was signed and when it expires. They count against the run's caps and the project's daily bytes while they're out. | Hosted runs send their logs while every person's machine is asleep, and the caps hold then too. | partly: those of runs that go with their projects, go, and their files with them. Every row goes a day after its URL expires; the file at a key nobody said they used goes from the bucket then. |  |
| `agent_sessions` | **plaintext** | A thread's agent session (M254): its project, the thread it was asked in (a room and a message number), whose mention started it (it runs as them, on the project's key) and, when their agent asked for them by grant (aru-121), that agent's machine and agent block (Arugula #1393: its asks go to that block first), the hosted workspace it runs on and that box's machine (the only one whose reports move it), its agent block, repo and the one branch it may push, its state (queued, working, needs input, done, failed, unresponsive or stopped), when the platform last heard from the box, the last tool it ran and the last error it hit (as the agent said it), the draft PR its asker sent (or the one opened from its branch), how many times CI sent it back, when that PR merged (its thread is done then), and its times; and (M264) what it is to its thread (the thread's own, a Try 3's sibling of another session, or a review of one) with that session, the agent it asked for (Claude Code or Codex), and on a Try 3's parent the one kept, who picked it and when. | A session is asked for, followed and shown in its thread with every person's machine asleep; the box it runs on is the project's, not theirs. | partly: the sessions of projects that go with it go. The rest stay, naming no one who asked. | E2B |
| `session_events` | **plaintext** | An agent session's history, append-only (never changed, and never deleted while its session is there): each change of state, error and turn's result, numbered in the session, when, a small detail (the prompts a turn started with, the question it asked, why it failed, the error, the branch it pushed with its commits and diffstat), and, when the box's machine reported it, that machine's id, its report number and its signature over it. | A session's history shows, and is checked, with every person's machine asleep. | partly: those of sessions that go, go. The rest stay as written: they name machines, not people, and a signature names its signer. |  |
| `session_prompts` | **plaintext** | What starts an agent session's turns: each prompt's text as written, who wrote it (an account, or a GitHub login for text from GitHub, with its author_association), and whether it's queued, sent to the box or dropped, and when. | A prompt queued in a thread waits for the session's box with every person's machine asleep. | partly: those of sessions that go, go. On the rest its prompts stay blank, with no author, and those still queued are dropped. | E2B, Anthropic |
| `session_actions` | **plaintext** | What people asked of an agent session that only its box can do (M257): answer its open question (the answer as given), approve or deny its open permission (the option, or why not), or cancel the turn; who asked, when, and whether the box did it (with the number of the report that said so) or the session ended first. | A teammate answers a session's question from their phone, and the box picks it up, with every person's machine asleep. | partly: those of sessions that go, go. On the rest they stay, naming no one who asked, an answer's text blanked. | E2B, Anthropic |
| `pr_drafts` | **plaintext** | An agent session's pull request as its asker drafts it (M259): the session, the repo, its branch and base, the title and body (prefilled from the repo's PR template and the session's turns), whether it opens as a draft on GitHub, its state, and the PR's number and URL once its asker sent it. | The asker edits and sends a session's PR from their phone with every machine asleep. | yes: its PR drafts, and those of sessions that go with it. A sent PR stays on GitHub, and its link on the session. | GitHub |
| `session_feedback` | **plaintext** | What came back from GitHub to an agent session (M260): a CI round (the head commit whose checks failed) or a review (its id, the PR's number, the reviewer's GitHub login, numeric id, author_association and the review's state), when it's due, and whether it was sent to the session (the prompt, and a CI round's number), refused (the session had its CI rounds) or dropped (the session had ended, none of its failed checks is one the base branch requires, or the review's author may not push to the repo). | CI fails on a session's PR, or a teammate reviews it on GitHub, and the session takes it up with every person's machine asleep. | nothing of one: it names GitHub's people, not accounts. Those of sessions that go, go. |  |
| `session_feedback_items` | **plaintext** | What a session's feedback gathered (M260), each once: a failed check's name, conclusion, link, the GitHub App that ran it and the end of its output, or a review's text and its inline comments' text with their file and line, as GitHub's webhook brought them. | A session's CI round or review is gathered from GitHub's webhooks with every person's machine asleep. | nothing of one: gitHub's text, not an account's. Those of sessions that go, go. | E2B, Anthropic |
| `boards` | **plaintext** | A project's board: its title, goal and done note, who made and closed it (a person, or the machine of their agent) and when; for a board made from a Plane epic, the epic's mirrored id and what it and its connection were called, and how many children a full board left out (#483); and the machine and session that lead it, and since when (#414). | A board shows on a teammate's phone with every machine asleep. | partly: those of projects that go with it go. The rest stay, with no creator. |  |
| `board_entries` | **plaintext** | A board's groups and rows, in order. A group is a zone entry of kind group: a named section the board's author set (aru-125). A row: its one-line note, what it points at (a forge item, an issue, a run or a Cloud workspace by id, an agent block by machine and pane, or a link by its URL), its group if it has one, the work item its issue is (#405), whether an epic's sync added it (#483), a status from before lanes, which writes no longer set, and a lane a person set by hand with the lane the work derived then, who and when (#494); each with its rev, which a write must name; and, for a row an agent added, its machine. Otherwise a row's lane follows the work and is never stored. Zones that were lanes in all but name went at the first start after lanes. | A board's rows are read and edited from a phone with every machine asleep. | partly: those of projects that go with it go. The rest stay: they name no account. |  |
| `project_docs` | **plaintext** | A project's own Doc (aru-118): its title, who made it (a person, an agent session by its id, or a machine's agent with the name of its session and its Claude Code conversation's id, Arugula #1258, #1933), how it is laid out (doc, tabs or prototype), how many times it changed, and when it was made and last changed. A Doc a machine moved to a team names that machine and its own id for the Doc (Arugula #863). | A teammate reads a project's Doc on their phone with every machine asleep, and a session's agent on a Cloud workspace writes one. | partly: those of projects that go with it go. The rest stay, with no maker. |  |
| `project_doc_sections` | **plaintext** | A project Doc's sections, in order: each one's heading, its intent while it's pending, its Markdown once it's written, and how many times it was written. | A project's Docs are read and written with every machine asleep. | partly: those of projects that go with it go. The rest stay: they name no account. |  |
| `project_doc_assets` | **plaintext** | A project Doc's pictures (#418): each one's name, its type, its size, a number that changes when the name is written again, and the PNG, JPEG, GIF or WebP bytes themselves. | A teammate reads a Doc's pictures with the machine that drew them asleep. | partly: those of projects that go with it go, with their Docs. The rest stay: they name no account. |  |
| `project_doc_links` | **plaintext** | A team Doc's public link (Arugula #871): its id at the hub, its key, the version served and the Doc's rev sealed into it, and who made it and when. The key is a secret the platform keeps with the Doc so the people who read the Doc can open and update the link; the hub's `doc_links` never has it. | A teammate opens or updates a team Doc's public link with every machine asleep. | partly: those of projects that go with it go, with their Docs. The rest stay: the maker is a name in the row, and the Doc is the team's. |  |
| `board_attachments` | **plaintext** | What is attached to a board's row: work (a PR by its mirrored id, an agent block by machine and pane, or a run) or proof (a run or an https link), with the machine whose agent attached it, if one did. | A board shows what a row's work is, and whether it is proven, on a phone with every machine asleep. | partly: those of projects that go with it go. The rest stay: they name no account. |  |
| `board_docs` | **plaintext** | The Docs of a board (Arugula #517), in order, in its strip or on one row: each Doc a project Doc by id, or a machine's Doc block by machine and id with the title it had when linked, who linked it (the account, and the machine whose agent did, if one did) and when. | A board lists its research and prototypes, and opens a project Doc, on a phone with every machine asleep. | partly: those of projects that go with it go; a row's go with the row. The rest stay, with no one who linked them. |  |
| `board_asks` | **plaintext** | A question on a board's row that a person answers (Arugula #367): who it is for, the question, why, its options and recommendation, who asked (a person, or the machine of their agent, and its conversation, which the answer is told to: Arugula #1465), and once answered, the answer, who gave it and when; or, taken back by the agent that asked (Arugula #1627), its note, whose agent and when, with no answer; and, cleared because its work closed first, what the closer went with (Arugula #1871); and whether it asks for an approval, which a close never approves (Arugula #2096); and the message that asks it in its board's channel (Arugula #2192). An answered or withdrawn one stays as the row's history. | A teammate answers an agent's question on their phone with every machine asleep. | partly: those of projects that go with it go, and those that name the account. Where it only asked or answered, its name goes. |  |
| `work_relations` | **plaintext** | A typed edge between two work items of a project (Arugula #403): blocks, before, relates, duplicate_of or discovered_from, from an issue or a mirrored item to another, who made it (a person, an agent, or Plane or GitHub for an edge read from there), the account and the machine, and when. Only blocks gates a row's being ready. | A board says what a row waits for, and which rows can start, on a phone with every machine asleep. | partly: those of projects that go with it go. Where it only made one, its name goes. |  |
| `work_items` | metadata | One piece of work of a project (Arugula #405), made when a board takes a native issue, the GitHub issue it was exported to or a Plane item: its id and project. A board holds one row for it, whichever of its issues was added. | A board lists a piece of work once, on a teammate's phone with every machine asleep. | yes: those of projects that go with it. |  |
| `work_item_refs` | metadata | Where a work item lives (Arugula #405): one row for each issue it is, in a system (native, github or plane): the issue's id, the project, GitHub repo or tracker connection, and its key (`12`, `org/repo#12`, `ARUGU-12`) and link. | A PR's reference finds the board's row by any of its work's numbers, with every machine asleep. | yes: those of work items that go with their project. |  |
| `board_block_states` | **plaintext** | What a machine says of one of its own agent blocks, for the board rows that point at it: the state word (working, needs input, idle or closed), the branch, the short HEAD, whether it is pushed, the number of uncommitted files and the diffstat as three numbers, and the project and card it says it works on, kept only for a project its owner reaches through the machine's grant (Arugula #983). Never message text, file names, prompts or a transcript (aru-116). Set under the machine's boards.write grant, and shown only on boards of a project that grant covers. A change into needs input or to idle is also logged, as `session.needs_input` (with whether it asks a question or a permission, which isn't kept here) or `session.idle`, under the block's project (Arugula #1274). | A board shows what an agent was doing on a teammate's phone with its machine asleep. | yes: those of its machines. |  |
| `pane_asks` | metadata | The panes a machine last reported waiting on someone (Arugula #1431), the whole list replaced on each report: each pane's number, the kind of wait (question, permission, failure, gate, finished), since when, whether only a person may answer, and the agent block on the same machine that started it. Never what is asked (aru-116). Its owner's Inbox lists them; one the machine hasn't said again lately isn't. | Your Inbox and its count say which of your agents wait on you, on a phone, after the machine has gone to sleep. | yes: those of its machines; a machine's too when it leaves. |  |
| `machine_sessions` | **plaintext** | The sessions a machine last reported, the whole list replaced on each report: each session's id and name, the project and card (a native issue's id) it works on, the GitHub repo (`owner/name`) that placed it in that project or that it was put there by hand (Arugula #1166), and its panes' numbers, kinds and cards. Ids, names and numbers only, never a pane's text, a prompt, a file name or a transcript (aru-116). Kept only for a project the machine's owner reaches through its boards.write grant, and listed to that project's members while the grant stands. | A project's Sessions list shows what is running on a teammate's machine, and where, on a phone with that machine asleep; Move to project says which of them a repo brings. | yes: those of its machines; a machine's too when it leaves. |  |
| `board_settings` | **plaintext** | A project's settings for its boards (Arugula #404): how many minutes a Doing row's agent blocks may sit idle before the row is stalled. A project with no row uses the default. | A board marks a row stalled on a teammate's phone with every machine asleep. | yes: those of projects that go with it. |  |
| `deploy_approvals` | metadata | A deploy's approvals and denies (M218): S37's work approval over the deploy's operation (its environment, plan's digest, source and planned event's hash), confirmed by a project owner's passkey (v2, DK4: the passkey's assertion over the approval is its signature). Which deploy, its event in the log, the decision, the operation's hash, the approver's account, by when the apply must start, the passkey assertion checked over the approval (credential id, clientDataJSON, authenticatorData, signature), and when; for approvals from before DK4 (v1), the device that signed and its name then, and its signature; and when a start used it up, by which run (M219). | An owner approves a deploy from their phone and a driver run checks it, with every machine asleep. | partly: those of projects that go with it go. The rest are kept as signed, the account's id in them included, as its events are: rewriting one would break its signature. |  |
| `deploy_runs` | metadata | The run that applies an approved deploy (M219): which deploy and run, the approval it applies, the hosted workspace it runs on, the environment's driver then, when it was made, when its machine was given the environment's secrets (once), and when the project's owners were told its apply failed (once). No secret: those are sealed in project_secrets and given only to the run's machine, while it runs. | A deploy's run applies it on the project's hosted workspace, and its log takes the deploy's start only from that run, with every owner's device asleep. | partly: those of deploys that go with its projects go. |  |
| `deploy_plans` | metadata | A chant-fly deploy's plan (#1985): who asked for its approval and when, its plan run and that run's box, when the run's machine was given each of its two tokens (GitHub tokens minted for it, once each: one that reads, to fetch the commit, then one that writes, to push chant's ledger), and the chant gate the plan stopped at (op, gate, chant's plan digest, its run and time) or why it didn't get there. No secret: the tokens are minted for the run and never kept. | A chant-fly deploy's plan runs on a box of its own before anyone approves it, and the ask is recorded once it planned, with every owner's device asleep. | partly: those of deploys that go with its projects go. |  |
| `platform_migrations` | metadata | Which of the platform's numbered migrations (M142) its database has: each one's number, name, checksum, whether it's additive (older builds may start past it) and when it ran, or that it was found already in place on a database made before migrations. | The platform checks its tables are the shape its code expects before it serves anything, whether or not any machine is up. | nothing of one |  |
| `hosted_workspaces` | metadata | A hosted workspace (M179), told apart by its `purpose`: a Cloud workspace for people (`workspace`), one a deploy runs on (`deploy`, M219) or a snapshot's builder (`snapshot`, M263). Its project, name and spec (clone URLs, packages, its setup script and the names of the env vars it takes), the spec's hash and the one its box was built from, the provider, the template and sandbox id of its box, its state, what was asked of it, the create's journal, when its enrollment runs out, the hosted machine it enrolled as, the digest of its egress rules (M185), the last error, the worker's lease, who made it and when; and how its box's setup goes (M183): its status, its step, the pane it runs in, and a failed setup's reason as a fixed code, never the pane's text. | The platform makes, wakes, pauses and deletes hosted workspaces' boxes itself, and the page lists them, with every machine asleep. | partly: it stops naming the account as its maker. Workspaces in its personal project and its disbanded teams' projects are deleted, boxes and all, by the worker; their rows stay, marked deleted. | E2B |
| `hosted_removed_machines` | metadata | A hosted machine the hub says an owner removed (Arugula #744): the workspace, the machine and when, until the platform's worker fails the workspace. | The platform's worker fails the workspace, and ends its runs and sessions, with every machine asleep. | nothing of one |  |
| `hosted_workspace_secrets` | **plaintext** | A secret a hosted workspace takes, by name, and where its value is: sealed here with its project's key (project_keys), or in the provider's secrets broker; for the clone secret, the hosts it may be sent to. | A hosted workspace's box is made and rebuilt with every machine off. | partly: they go with their workspace, when the worker deletes it. | E2B |
| `project_keys` | **plaintext** | A project's data key (M209), which seals that project's secrets, wrapped by the master key control holds apart from the database; which master key wrapped it (a hash of it), when it was made and when it was last re-wrapped. Rotating the master key re-wraps these and nothing else. | A project's secrets are opened for its workspaces and deploys with every machine off. | partly: a personal project's keys go with it, and so do a disbanded team's; other teams' stay. |  |
| `project_secrets` | **plaintext** | A project's secret that has no table of its own, such as a deploy environment's (M217), by name, sealed with the project's key. And a project's own secrets (`project/<NAME>`, M230), set by name by agents with no machine, each with who last set it and through which agent token. And its CI alerts key (`ci_alerts/key`, native #774), which checks chant's signed events, and the tokens of its team's channels' webhooks (`chat_webhooks/<id>`, Arugula #963), which check their posts. | Deploys run with every machine off. | partly: a personal project's secrets go with it, and so do a disbanded team's; other teams' stay. | Infisical (the operator's) |
| `hosted_ports` | metadata | A port of a hosted workspace (M186), its label, and while it's public (M187) its preview id (32 random hex characters, the label of its host under the preview domain), who made it public or last renewed it, and until when. | Previews are served and expire with every machine asleep. | partly: it stops naming the account as who made a port public. They go with their workspace. |  |
| `hosted_transcripts` | **plaintext** | An agent block's transcript from a hosted workspace's box, sent as it closes (M184) or just before the box is rebuilt (Arugula #209): its project, workspace, machine and block, the agent, its title and working directory, when it ran, and its text (prompts, the agent's messages and tool calls, cut to 768 KiB), kept read only. Transcripts copied from a beta Cloud workspace's tabs when it moved off Managoat (M189) are kept the same way. | A project's people read what its hosted workspaces' agents did after the box is paused, rebuilt or deleted. | partly: those of its personal project and its disbanded teams' projects go. A team's stay with its project: its other people read them. |  |
| `hosted_snapshot_orphans` | metadata | A hosted workspace's snapshot (M263, an E2B template id) that the provider still held when its workspace was deleted for good, whose workspace and project it was, since when, and when the worker last asked to delete it. | The worker deletes it at the provider with every machine off. | nothing of one: it names no account. A row goes once the provider deletes the snapshot. | E2B |
| `hosted_usage` | metadata | When a hosted workspace's box ran (M188): its workspace, project and box, its size (vCPUs and memory), and each running interval's start and end. | The platform meters boxes from their lifecycle, which runs with every machine asleep, and the operator reads what they cost. | nothing of one: it names no account: a workspace's project and box ids only. It stays when the workspace goes: it's the platform's own meter, which it checks against E2B's record in hosted_usage_provider. | E2B |
| `hosted_usage_provider` | metadata | What E2B says a hosted workspace's box ran (M188), from its lifecycle events: how many runs, their milliseconds, vCPU-milliseconds and MiB-milliseconds, and when it was read. | The platform checks its usage against E2B's record with every machine asleep. | nothing of one: it names no account: a workspace's project and box ids only. | E2B |
| `environments` | metadata | A project's environment (M217): its name in the project, the driver that applies its deploys (chant-fly, apps-platform, arugula-release), the names of the secrets a driver run gets (never their values: those are sealed per project, M209), its driver's settings (M220: for chant-fly, the Fly app and where its chant op is; M221: for arugula-release, the bump and the lane; nothing secret), and its times. | Deploys are planned, approved and applied through control with every machine asleep. | partly: those of projects that go with it go. |  |
| `deploys` | metadata | A deploy to an environment (M217): what it deploys (a commit's sha or an artifact's digest, and where), the plan's digest, its state (S37's, with planned and stale), where its plan is in the environment's log, the run that applied it, who planned it (an account, and the machine when its agent did), what the platform read of a commit when it planned it (its subject, and a release's expected version; both unsigned, #333), and its times. | A deploy waits for an owner's approval and is applied by a driver run on the platform, with every machine asleep. | partly: those of projects that go with it go. The rest stay, naming no planner. |  |
| `deploy_artifacts` | **plaintext** | A source shipped to one of a project's planter-ship environments (M233): the gzipped tar of an app's source an agent (or a person) shipped, by its SHA-256, the project, its size, the account that shipped it and when. The deploy's source names it; the deploy's box reads it to apply it. Kept once its deploy is planned, and gone once no deploy that names it is waiting or running (30 days at most); a project keeps at most 200 MiB. | An agent ships while every machine is asleep, and the deploy's box, made for it after an owner approves, reads it then. | partly: those of projects that go with it go. The rest stay, as their project's. |  |
| `planter_app_claims` | metadata | A shipped app's name (M233), claimed by the project whose planter-ship or planter-promote environment named it first, and when: one project per name. | Environments are made and deploys planned with every machine asleep, and each checks the name is the project's. | partly: those of projects that go with it go. The rest stay, as their project's. |  |
| `deploy_events` | metadata | An environment's deploy log (M217): append-only, a hash chain per environment that anyone can verify. Each event says which deploy, what happened (planned, requested, approved, denied, canceled, expired, started, succeeded, failed, staled), who (an account, an agent's owner and machine, a run, or the platform), when, a small detail (the source and plan's digest, the run, the approval), and its hash and the one before. | Approving a deploy checks its environment's log (the stale rule), with every machine asleep. | partly: those of projects that go with it go. The rest are kept as written, the account's id in them included: an event is never rewritten, and rewriting one would break its chain. The id names no one once the account is gone, so they show as a deleted account. |  |
| `project_inference_keys` | **plaintext** | A project's own inference key (M185), one per provider (Anthropic, OpenAI), sealed with the project's key (project_keys) or, until it's re-sealed, the master key control holds apart from the database, who set it and when. Control opens it only to write it into the project's boxes' egress rules, where E2B's proxy sets it on their requests to the provider, and (Anthropic's, M231) to set it on the calls the inference broker makes for the project, or, a personal project's, for its account; it's never answered back. | A hosted workspace's agents run on the project's key with every other machine asleep, and the page shows whether it's set. | partly: it stops naming the account as who set a key. Keys of its personal project and its disbanded teams' projects are dropped by the platform's sweep. | E2B, Anthropic |
| `hosted_turns` | metadata | An agent turn on a hosted workspace's box (M185): the workspace, the provider, whose key paid (the project's or the platform's), the account it's for (whose caps a platform turn counts against, or a thread session's asker, M254), and when it started and ended. Kept 30 days. | Caps on the platform's key are checked when a hosted box starts a turn, with every other machine asleep. | partly: it stops naming the account; the turns stay until they're 30 days old. |  |
| `inference_calls` | metadata | A call the inference broker made to Anthropic for a project (M231): the project, the account it was for and the registered client that made it (studio's lobby), whose key paid (the project's, an account's own, which account's, or the platform's), whether it's running, settled or kept at its reservation, the model, the provider's status, the tokens and web searches it reported, what it was reserved at and what it cost at list prices, and when it started and ended. Never a prompt or an answer. Kept 90 days. | The broker checks an account's month on the platform's key against its cap before each call, and a project's members see what its calls cost, with every machine asleep. | partly: it stops naming the account, as whose call and as whose key paid; the calls stay until they're 90 days old. | Anthropic |
| `inference_consents` | metadata | An account letting a registered client of the inference broker act for it (M231): which account, which client, and since when. Off until the account turns it on. | The broker checks it on every call a client makes, with every machine asleep. | yes |  |
| `client_consents` | metadata | An account letting a registered client (studio's lobby) see its projects and its role in each, and keep the client's apps in the ones it edits (M236): which account, which client, what, and since when. Off until the account turns it on; unlinking the product ends it. | The client asks on the account's behalf whenever someone opens or lists its apps, with every machine asleep. | yes |  |
| `client_apps` | metadata | A registered client's app (studio's `app-xxxxxxxx`) and the project it's in (M236), so its owners are the project's members: the client, the app's id and title, the project, and who put it there and when. | The client reads it to list and open its apps, with every machine asleep. | partly: deleting an account forgets it as `added_by`; its personal project's apps go with the project. |  |
| `client_secret_grants` | metadata | A project's own secret a registered client may send for one of its apps, to one host (M236): the project, the client, the secret's name, the app, the host, who asked (an owner, through the client) and when, who let it and when, and how many reads and the last. Never a value. | Studio's egress broker reads the secret on its apps' behalf, with every machine asleep. | partly: deleting an account forgets it as `granted_by` and `requested_by`; its personal project's grants go with the project. |  |
| `client_secret_events` | metadata | What happened to a client's reach into a project's secrets (M236): asked for, granted and revoked by an owner, read by the client for one of its apps and host, ended when the app moved or went, with when. Never a value. Kept 90 days. | Written as the client reads, with every machine asleep, for the project's owners to see. | partly: deleting an account forgets it as the owner who granted or revoked; its personal project's events go with the project. |  |
| `run_grants` | metadata | A project's standing grant for runs (M211): the bytes a project owner confirmed with a passkey (DK6; before, signed with a device) (that the platform may start and instruct runs on the project's hosted workspaces, under its delegation, until it expires) and the passkey's assertion (or the device's signature), its id, the delegation and the granting account (or signing device) it names, when it was made and when it expires, who sent it and when, and when a newer grant replaced it; and once revoked (a revoke takes back every grant of the project under its delegation made by its time), the revoke's bytes, its assertion (or signature) and time, when the platform took it, and whether the runs going were to stop. | Scheduled and event runs start under it with every owner's device asleep, and the platform sends it to the hosted machine with each start. | partly: it stops naming the account as who sent it. The grants of its personal project and its disbanded teams' projects are deleted. A grant it made stays, and hosted machines stop accepting it once the account isn't an owner (or, a v1, once its devices aren't an owner's). |  |

### Who else sees it

- **Litestream's bucket:** Litestream copies the whole database to a bucket (Cloudflare R2, for the hosted control), so every table is there too, for as long as control's backups are kept. On Postgres, the platform's tables go there in its nightly dump instead: encrypted, kept 30 days. Secrets are there sealed, and their key isn't.
- **The run-log bucket:** Runs on hosted workspaces (and only those) send their logs, the whole of their pane's output, and the files they leave as artifacts to a bucket in Cloudflare R2 (M213), through URLs the platform signs for one run at a time. The platform reads them and serves them to the project's members, with every machine asleep. The bucket deletes them after 30 days, and the platform forgets their rows then. A person's own machines never send any.
- **E2B:** E2B runs hosted workspaces' boxes, so it processes their contents: it holds each box's disk and memory (the repos, files, terminals and agent conversations in it) while the box lives, paused too, the env and metadata each is made with (the workspace, project, release and template ids), its egress rules (which hold projects' own inference keys, and name the platform's), and the platform's inference keys in its secrets broker. It records each box's runs (when, how long, its size), which it bills by and the platform reads back to check its own usage.
- **Anthropic:** The inference broker (M231) forwards Claude calls to Anthropic for a project's members and for registered clients (studio's lobby): Anthropic gets each call's prompt and answer (they pass through the platform, which keeps neither), and the key that pays (a project's or an account's own, or the platform's), and bills that key's owner.
- **PostHog:** PostHog gets product events, when control has a key for it: account, team and machine ids, a machine's version, OS and arch, plans, Labs flags and counts. No names, logins, addresses or content. Deleting an account has PostHog delete its person and the events it captured (`third_party_erasures`).
- **GitHub:** GitHub signs people in: it knows the identities control keeps for it. Through the GitHub App, linked repos' PRs, issues, checks and content come from it, it makes every token control mints and sees each one used, every draft sent goes to it, and it sends the webhooks.
- **Infisical (the operator's):** The operator's Infisical, which materializes secrets into home-cloud's Kubernetes, gets the values of the project secrets the platform projects there (M235): an app's secrets, set through the platform, written as redone's writer identity into the app's folder, when the projection is on. The platform's sealed copy is the truth; Infisical's is a copy the operator holds.
- **Stripe:** Stripe bills, when control has a key for it: it holds the customers and subscriptions control keeps ids for, and gets sandbox minutes. Deleting an account has Stripe delete its customer, and those of the teams that go with it (`third_party_erasures`).
- **LiveKit:** LiveKit carries voice calls (aru-146), on LiveKit Cloud under Arugula's project, when control has a key for it. Control gives each join a token for one call, and LiveKit sees what it says: the name it's shown by, the account's id, the zone that pays (a team's id, or the account's), a character's id and its owner's account id, a transcribing machine's id, the chat room's id, and LiveKit's room, named by an HMAC of it. It carries the call's audio, and the live transcript lines and push-to-ask as data. Calls aren't encrypted end to end yet (Arugula #2360), so LiveKit's servers can reach the audio and those lines as they pass. Nothing records the audio, and LiveKit's agent observability is off. LiveKit Cloud keeps its own record of each join for 60 days: its identity, name, times, rough location, device, OS, browser and bytes. It has no API to delete one person's sooner, so deleting an account tells it nothing: its records age out. It sends the webhooks `call_people` and `call_usage` are made from.
- **The email provider:** When control sends email (#1609: security notices, and the link that verifies an address), the provider behind its SMTP URL (Postmark or Resend for the hosted control) sees the address and the email: a short notice, never a terminal's or chat's content. Off when no SMTP URL is set.

### Never stored

- private keys of any device or machine, and passkeys
- terminal bytes, snapshots, logs, scrollback; the lines of a pane nobody quoted into chat. The relay can read what it carries as it passes, and writes none of it down. One exception: a run on a hosted workspace sends its log to the run-log bucket (below), which the platform reads
- link keys (a link's fragment), and Shared Docs' keys
- the push payloads machines send, in the clear
- a person's own credentials: GitHub's OAuth token (used once at sign-in), the one-use user token a send is made with (used for one call, then revoked), forge tokens

<!-- End of what `just control-tables` writes. -->

Logs follow the same rule: nothing a daemon sends inside a stream is
logged, and chat's text isn't logged either.

## Open items

These are pending the phone runs (see the spike README):

- PRF on real devices (the go/no-go table above);
- the cellular round trip through the relay, against the relay's 30 ms budget;
- link-preview behaviour in Slack and iMessage.
