# `control.json` as the code before #672 wrote it

One file per kind of machine and purpose, as `crates/daemon/src/control.rs`
wrote them before a machine's kind was one type (Arugula #672), with what
what it decides beside each. The test
`control::tests::control_json_from_before_the_kind_was_one_type_loads_and_decides_the_same`
loads each, checks what it writes back reads the same, and checks it decides
as recorded.

Since device keys went (Arugula #2308) a personal or team machine's file
loads joined on control's word, and nobody gets in by a device's
certificate, so the records changed then: `ARUGULA_WRITE_FIXTURES=1` on that
test writes each `<name>.who.json` again from what the code decides now. The
`<name>.json` files themselves are still as the code before #672 wrote them.

| File | What it is |
|---|---|
| `personal-joined` | Just joined to its account: what `join` saves |
| `personal` | After refreshes: a removed device, a login, a move back from a team, a person (`s`) and two teams sessions were shared with (`t2`, and `t3` locked by its owner; this account is an editor in both), a person and a team control left out |
| `team-joined` | Just moved into team `t1`: the pin, no roster yet |
| `team` | The roster checked, members' certificates (one of `e`'s devices removed), their names, `x` taken out of the team |
| `team-locked` | The same, locked by an owner's signed word |
| `hosted-account` | A people's workspace of an account's project, with pinned passkey logs |
| `hosted-team` | A people's workspace of a team's project |
| `hosted-team-locked` | The same after two refreshes: `x` taken out between them, and the team locked |
| `hosted-deploy` | A deploy's box of an account's project |
| `hosted-deploy-team` | A deploy's box of a team's project |
| `hosted-snapshot` | A snapshot's box of a team's project |
| `hosted-both` | A deploy's box told at a refresh that it's a snapshot's: both flags set |

Beside each `<name>.json`:

- `<name>.who.json`: what the code decides from it, as the test's `outcomes`
  function prints it: whom control is told to route, and for agents, the
  roles it gives, who may sign for its project, the pinned passkeys, and
  what it says of itself and of each account. (Before Arugula #2308 it also
  said which devices got in, and a `<name>.accept.json` beside it which
  other hosted machines it accepted by their owners' certificates.)

## How they were made

Not by an old release: by the code on `origin/main` at
`3665923e7c1bcd246c53d7e5404b711b278ee26d` (2026-11-04), the last commit
before #672, whose `Saved` still had the kind spread over `team`, `roster`,
the team's fields and `hosted` with its `deploy` and `builder` flags. That
code wrote the files through its own `serde_json::to_vec_pretty` and the
decisions through the same `outcomes` function the test uses now, written
against the old types. The keys are made for the fixtures and their private
halves were never kept; the files hold public keys and signatures only.

`generate.patch`, in this directory, is the generator: the ignored test and
the `outcomes` function on the old types, and `peer::accept_hosted` made
`pub(crate)`. It applies to that commit, not to a tree that has #672. To
make the fixtures again, from a checkout of this repository:

```sh
here=$PWD/crates/daemon/tests/fixtures/control-json
git worktree add /tmp/arugula-before-672 3665923e7c1bcd246c53d7e5404b711b278ee26d
cd /tmp/arugula-before-672
git apply "$here/generate.patch"
CARGO_TARGET_DIR=$HOME/.cache/arugula-before-672-target \
  cargo nextest run -p arugulad-base --run-ignored only -E 'test(zz_write_control_json_fixtures)'
cp crates/daemon/tests/fixtures/control-json/*.json "$here/"
cd - && git worktree remove --force /tmp/arugula-before-672
```

Every run makes new keys, so the files differ each time; what they decide
doesn't. The generator writes the old records (and the `.accept.json` files,
which nothing reads now); run the test with `ARUGULA_WRITE_FIXTURES=1` after
copying them in.
