# Testing

Every test runs the real binaries as child processes, each with its own
temp state directory and a port the OS picks. Anything outside Arugula
(GitHub, an agent, Stripe) is a fake served by the test or a
small script, or a response recorded from the real service and checked in.
Nothing in the default run costs money, and no test waits for a person:
what still needs one is listed under [By hand](#by-hand).

Control and its platform, and the tests that start them (control-smoke,
the test stack's `control` profile, the platform on Postgres, the specs
that start a control, and the Mac checks that sign in to one: real Safari,
the iOS Simulator, the app in cloud mode and J2a), left this repository for
the cloud's own. Sections below that still describe them are history: they
run there now, against this repository at a pinned commit. There, the
`control` profile goes over this repository's test stack (its boxes,
`testnet/`) with `just testnet`, and guest_ssh.rs's jump host test became
its `guest-hop` claim; real Safari is `just macos-safari`, on this
repository's VM harness. The iOS Simulator (parked, #257), the app in cloud
mode and J2a's Mac half weren't brought over: they're in this repository's
history, before the commit that moved control out.

```sh
just test        # Rust tests, the web typecheck, e2e-interop
just check       # just test, plus rustfmt and clippy (what CI runs on Linux)
just e2e         # the browser tests, in the system Chrome and WebKit
```

A test that can't run without its infrastructure fails, saying what to
run. Missing Docker fails ([Tests that need Docker](#tests-that-need-docker)),
and so do missing tart and its base VM ([the tart VM](#a-fresh-mac-the-tart-vm-harness)).
Only `ARUGULA_SKIP_DOCKER=1` and `ARUGULA_SKIP_MACOS_VM=1` skip them,
and they print that nothing ran; CI sets neither. Tests that need a secret
or an account skip without it and name what's missing
([Tests that skip without a secret](#tests-that-skip-without-a-secret)).

## What runs where

| Command | What it runs | In CI |
|---|---|---|
| `cargo nextest run --workspace` (in `just test`) | unit tests in every crate, and the daemon's integration tests in `crates/arugulad/tests/`, `ssh.rs` and `reboot.rs` among them (Docker); the [client fixtures](#client-fixtures) both ways | Linux and macOS |
| `just e2e-interop` (in `just test`) | the browser's end-to-end crypto (`web/src/shell/e2e`) against Rust's (`crates/e2e`): certificate vectors made by `crates/e2e/examples/interop.rs` and the ones checked in (`crates/e2e/fixtures/`), and a Noise handshake with its `responder` | Linux and macOS |
| `just e2e` | the Playwright specs in `web/e2e/` against throwaway daemons (`just e2e <url>` tests a running one): the `chrome` project, and `webkit` for `*.webkit.spec.ts` | Linux (Playwright's Chromium and WebKit) |
| `just journey [j1\|j2a\|j2b\|j2c\|j5\|j6]` | a new user's journeys ([below](#a-new-users-journeys)): one person from no account to a terminal, two people linking up, someone who won't read docs, and two people on a tailnet with no control; each ends with an annotated graph in `web/journey-reports/` (local, never committed) | Linux, in the e2e shards (they're specs in `web/e2e/`) |
| `just e2e-webkit` | only the `webkit` project: Safari's engine, for device keys (#94) and the one-click invite (#137) | macOS |
| `just contract-compat` (in `just check`) | `contract/` against its merge-base with origin/main: fails on a removed route, operation, type, field or value, a field made required or a changed type, unless a `Contract-break:` line names it ([contract/README.md](../contract/README.md#compatibility)); its tests are in `just test-scripts` | its tests only (#1139 asks for the check) |
| `just older-daemons [VERSION...]` | this checkout's page against released daemons ([below](#the-page-against-released-daemons)): by default the oldest and the newest release of the last 30 days | no (#808 asks for it) |
| `just testnet up`, `test`, `break` (`ssh`) | the Docker test stack's claims ([testnet/README.md](../testnet/README.md)), then each claim under `BREAK=1`, where it must fail | Linux |
| `just forges`, `just testnet-editors` | real forges and VS Code over Remote-SSH, in Docker ([below](#real-forges-two-hosts-vs-code-over-remote-ssh)) | the forges nightly (`forges-nightly.yml`) |
| `just macos <test>` | the tart VM's checks: `tools` (launchd with no GUI session, [below](#a-fresh-mac-the-tart-vm-harness)), `journey-j3`: the app installed by hand over an older daemon, and `journey-j4`: an agent installing over ssh, all graphed ([below](#a-new-users-journeys)) | no |
| `just desktop-check` | rustfmt and clippy for `crates/desktop` | Linux |
| `just crate-boundary` | only the shared crates cross between the daemon's workspace, `native/core`'s and the desktop app's, and the shared ones build without the daemon's (`scripts/crate-boundary.mjs`, #809; the cloud's repo runs it on its crates) | Linux and macOS |
| `just native-check` | rustfmt, clippy, tests and the smoke test for `native/core`, its Kotlin side (`--all-features`) too | Linux |
| `just native-android` | Builds `native/core` for Android (both ABIs) as its Kotlin library and the app on it (a debug APK), and runs the core's instrumented tests on an emulator (`native/android/test-emulator.sh`); needs `native/android/setup.sh` and `/dev/kvm` | no, nightly on a GitHub runner (`native-android.yml`) |
| `just native-ios` | Builds `native/core` and the iPhone app for iOS, and runs the core's smoke test on a simulator when there is one | no, nightly on jake-mini (`macos-vm.yml`), which has Xcode's iOS SDK |
| `just desktop-xvfb` | the Linux desktop app under Xvfb in a container (`packaging/desktop/xvfb/`): `join` (#204), `app` (`bare`, `links` and `nautilus` among its claims), `stale` (#317), `platform` (M157), `first` (Arugula #2398) and `offline` (Arugula #2433) (see [The desktop app's tests](#the-desktop-apps-tests)) | Linux |
| `just desktop-packages ARCH` | the .deb on Ubuntu 22.04 and the .rpm on Fedora 42 install and claim `arugula://` (after `just desktop-linux ARCH`) | no |
| `testnet/macos/desktop.sh`, `testnet/macos/update.sh`, `testnet/macos/stale-daemon.sh` | the macOS app from its .dmg in a fresh tart VM, its updater, and a daemon older than the app's (#661) | no |
| `just check-core` | clippy and the daemon's and CLI's tests without the `labs` feature (the core; #452), the `forge` and `editor` features on | Linux and macOS |
| `just check-features` | clippy for the daemon with no features, with only `forge` and with only `editor` (#461); not in `check` or CI | Linux and macOS |
| `just check-macos` | clippy for the macOS target from Linux (compiles, doesn't link) | Linux |

CI (`.github/workflows/check.yml`) runs on pushes, every job it can at
once (#287); a new push to a branch cancels that branch's run:
- **lint** (GitHub's runners): rustfmt (`just fmt-check`), shellcheck,
  `just test-scripts`, `just crate-boundary` and gitleaks
  (`scripts/ci-gitleaks`).
- On GitHub's runners (`ubuntu-24.04`), except **static**, **test** and
  **test-2**, on the home cloud's (`arugula-amd64`, a fresh pod per job;
  [development.md](development.md#ci)):
  - **build** and **static**: the debug binaries (with `--features
    debug-embed`, so they carry `web/dist`) and the box's static ones,
    once, handed to the run's other jobs as artifacts
    (`scripts/ci-env keep`, `.github/actions/setup`);
  - **clippy**: Linux, Apple silicon (`just check-macos`; Intel's runs
    weekly in macos-intel.yml), the desktop app
    and `just notices-check`;
  - **test** and **test-2**: `just test` in two halves on two pods
    (`just test-run 1` and `2`, nextest's `--partition count:N/2`), the
    box's binaries from static: each builds beside static and waits for
    them (`scripts/ci-wait-job`) only before its half runs. test-2 runs
    the doctests and e2e-interop too;
  - **e2e**: the specs (`E2E_SET=rest`) in twelve shards split by recorded
    time (`web/scripts/e2e-shard.mjs` from `web/e2e/durations.json`; refresh
    it with `just e2e-durations RUN` after a main run), each with its own
    test daemon on a free port. The shards run on GitHub's runners
    (`ubuntu-24.04`, since 2026-10-28), from build's binaries: they build
    nothing, and a VM of their own keeps other jobs' load out of their
    timings. The specs that time things (`E2E_SET=perf`: the
    frame rates, `editors.spec.ts`) run nightly instead
    (`.github/workflows/perf-nightly.yml`, since 2026-10-28). The frame
    rates are logged, and what the code does in a frame is asserted: a
    Canvas 2D scene's work against the frame its rate allows, the city's
    draw calls and triangles (#278); the editors' times to a file are reported against
    their 3 s budget (`web/e2e/timing.ts`) in the job's summary, over
    budget marked, and don't fail it (shared pods once put them over with
    nothing broken: 10 red main runs in a week);
  - **desktop-xvfb**: `just desktop-xvfb` (`join`, `app`, `stale`, `platform`, `first`, `offline`)
    in its container. It isn't named `desktop`, which is Windows'
    required one.
  Each job takes one of two build directories kept for its kind of job,
  and a test stack with its own name, ports and subnet (`scripts/ci-env`),
  so jobs and runs on geek don't share either.
- **macos (test)** (our Macs: a throwaway Tart VM per job, home-cloud's
  `mac_runner`, `runs-on: [self-hosted, macos-arm64]`, set up by
  `.github/actions/macos-setup`): `just test`, with
  `ARUGULA_SKIP_DOCKER=1` (no Docker there; Linux's test runs the ssh
  tests).

The jobs that rarely failed left check.yml on 2026-10-28 (#305): in
main's runs from 10-23, test-postgres failed 0 times in 73, testnet 0 in
107, stack 1 in 107, core 2 in 108 and macos (webkit) 0 in 110, and they
added the pod and Mac load that drove test's p90. They run in
`.github/workflows/rare-nightly.yml` every night on main's head, and on a
release candidate (`gh workflow run rare-nightly.yml --ref main -f
sha=SHA`, which `just release --rare` runs):
- core: `just check-core`, clippy and the daemon's and the CLI's
  tests with the `labs` feature off (#452);
- testnet: the test stack's ssh profile (its claims
  under `BREAK=1` are testnet-break.yml's, nightly);
- webkit: `just e2e-webkit` on our Macs.

It builds what testnet needs itself (rare-build and rare-static, copies
of check.yml's build and static). Its stack job, the specs on the test
stack, left on 2026-11-16 with nothing left to run (the netem spec moved
to arugula-salad/cloud with control). When every job passes, its last
job tags the commit `ci/rare/<sha>`, and a daemon release refuses a commit
without that tag (development.md, "Releasing"). A break these jobs would
catch now shows up at the nightly or the release candidate, after its
commit is green: that's the risk #305 accepted.

Pull requests run none of check.yml (the home cloud's pods take only
main's pushes). They run `.github/workflows/binaries.yml` on GitHub's
runners (`ubuntu-latest`): **binaries** (`scripts/check-binaries`) and
**quick**, the checks that take seconds and would otherwise first fail on
main after the merge, by the recipes main runs: rustfmt (`just fmt-check`,
also the desktop app's), gitleaks over the pull request's own commits
(`scripts/ci-gitleaks BASE..HEAD`; lint scans main's whole history, not other branches) and
`just notices-check` (cargo-about reads `cargo metadata` and the crates'
sources, no build; pnpm reads web's `node_modules`). Main still runs them
all (lint and clippy), for anything pushed without a pull request.

A pull request that changes `crates/desktop/`, `packaging/desktop/` (the
Xvfb scripts are in `xvfb/`) or binaries.yml itself also runs
**desktop-xvfb** there (`just desktop-xvfb`, #1677). A small
`desktop-changes` job asks the API for the pull request's files, so other
pull requests skip it. It builds the musl daemon and CLI itself
(`just static-daemon`; check.yml gets them from `static`), cold, and
pulls the test image from GHCR. A pull request that changes the iPhone
app or what it builds on (`native/ios/`, `native/core/`, the crates and
vendored Ghostty the core depends on by path, the toolchain's pins,
`scripts/native-notices`, binaries.yml or `.github/actions/macos-setup`)
also runs **native-ios** (`just native-ios`: the core for iOS, the app
for the simulator, `check-info.sh` and PushTests; #2215), on GitHub's
`macos-15` (our Macs' Tart image has no Xcode), so a fork's pull request
runs it too. `native-ios-changes` decides, as `desktop-changes` does;
a push to main that changes them runs it too. Adding the `full-check` label to a pull
request from a branch of this repository dispatches check.yml on that
branch (`.github/workflows/full-check.yml`, the same as `gh workflow run
check.yml --ref BRANCH`); a fork's pull request can't. To run it again,
remove the label and add it back. Nothing requires it: the merge queue
runs check.yml before a pull request lands (development.md, "Merging
through the queue").

Every pull request also runs `.github/workflows/pull-request.yml` (#306,
#917), on GitHub's `ubuntu-24.04` runners only, and it has to pass before
the pull request can be queued: the ruleset requires its **pr-gate**
(development.md, "Merging through the queue"). It was added because a
third of the queue's runs failed on what a pull request could have shown
on its own: of 40 failed groups (Nov 10-12), 26 were Rust tests, 10
clippy, and 5 a spec that imported a file nobody committed.

- **pr-plan** picks what the change reaches: the specs
  (`scripts/pr-plan`, below) and the Rust crates (`scripts/pr-crates`):
  the crates whose directory it changes, and those whose source names a
  changed file by a relative path (`../../docs/mcp-permissions.json`), as
  a nextest filterset of them and every crate that depends on them
  (`rdeps()`). A change to the workspace's config (`Cargo.toml`,
  `Cargo.lock`, `.cargo/`, `rust-toolchain.toml`, `.config/`, `vendor/`,
  the testkit) or to this workflow takes every test; one that reaches no
  crate (the web client, docs) takes none, and skips the two jobs below.
- **pr-clippy**: check.yml's clippy over the root workspace
  (`--all-targets -- -D warnings`) and `just workspace-guard`; not
  `check-macos`, the desktop app or the native core, which the queue runs.
- **pr-test (1)** and **(2)**: the whole workspace's tests built as
  check.yml's test builds them, and the ones pr-crates picked run in two
  halves under CI's nextest profile (the quarantine left out), with a
  systemd user manager (`ARUGULA_REQUIRE_SYSTEMD=1`). The tests on the
  Docker test stack (`ssh::`, `reboot::`: they need the box's static
  binaries), the doctests and e2e-interop are left to the queue.
- **pr-specs**: `playwright test --list` over every set (rest, stack and
  perf), both projects, so a spec that can't load fails in seconds
  whatever pr-plan picked, the nightlies' included. It needs web's
  packages and nothing built.
- **pr-talker-python-floor**: `talker.py test` under the lowest Python
  the call worker's header allows (`requires-python` in
  `crates/daemon/src/calls/transcriber.py`, read from it), since `uv` may
  give a user that one (Arugula #2272). The daemon's own test runs it only
  under the runner's `python3`.
- **pr-build** (the debug binaries, as check.yml's build:
  `.github/actions/build-debug`) and **pr-e2e (N)** run the specs pr-plan
  picked (`.github/actions/e2e-shard`, which check.yml's e2e runs too). A
  change to docs alone runs neither. Otherwise it takes the journeys and a
  few others, any spec it changes, and any spec whose name shares a word
  with a changed path, WebKit's (`*.webkit.spec.ts`) included; a change to
  `web/src/platform`'s own files (the app's frame) takes the `app-*` specs.
  `web/scripts/e2e-select.mjs` has the lists, and what every spec reads
  (`helpers.ts`, Playwright's config) runs them all.
- **pr-gate**: the verdict, failing when any job above failed.

So a green pr-gate doesn't mean the group will pass: the merge queue runs
every spec, every test, macOS and Windows before anything lands. The
`full-check` label runs check.yml on the branch for an earlier answer.
Nothing here needs a secret: with sccache's password (a branch of this
repository) the builds go through sccache, and a fork's compile cold. A
new push cancels the run before. The workflow also runs on `merge_group`,
where only pr-gate runs, and passes, since the ruleset requires it there
too. Its jobs are named `pr-*` so no `ci.green` phase matches them; their
ids are check.yml's (`build`, `clippy`, `test`) so they restore the build
caches main's jobs saved.

A commit on main whose required checks all passed gets a `ci/green/<sha>`
tag, and one that passed and then failed a re-run gets `ci/revoked/<sha>`
(chant's `ci.green`, #503). `chant.workspace.json` names the checks:
lint; build, static and clippy; test and test-2; the e2e shards;
desktop-xvfb (since 2026-10-28: it failed unseen while it wasn't
required); macos (test); and Windows' workspace, workspace-clippy and
desktop. The same tick also tags each lane in `ci.green.lanes` (#307):
`ci/green-app/<sha>` needs only the phases
the app ships from, and `ci/green-daemon/<sha>` needs them all,
as `ci/green` does; a lane's revocation is `ci/revoked-<lane>/<sha>`.
development.md ("Releasing") lists each lane's phases, and the release
that reads it. rare-nightly.yml's jobs aren't among them (#305), so they keep
check.yml's names, and its builds and its WebKit job have names of their
own (rare-build, rare-static, webkit). A skipped run counts as
passed. Every phase builds the newest commit (`"build": "newest"`, #1675):
one run at a time on main, and pushes that land while one runs leave only
the newest waiting; the ones in between get no run and no tag. A required
job that fails gets one retry, and if main's newest commit is still red
the tick bisects the unbuilt commits below it (dispatching check.yml at a
`ci/build/<sha>` tag) to name the one that broke it. Its records are on the
`chant/lifecycle` branch (`_ci/<sha>.json`). Since an unbuilt commit
may sit under a docs-only push, the jobs that skip on what changed
(`scripts/changed`) diff main against `chant ci base` (chant#4643): the
newest commit below whose record shows every required phase built and
passed there, not the push's previous one. When chant finds none, they run. The nightly workflows aren't required: `scripts/ci-nightly-red`
opens an issue for each whose newest scheduled run failed (below). `.github/workflows/chant-ci-green.yml` runs
`chant ci tick` when check, windows or windows-desktop finish on main, and
every 15 minutes. It's generated: after changing `ci.green` or those
workflows' job names, run the command its first line names (it also
writes check.yml's and windows*.yml's triggers and concurrency, and
chant-merge-queue.yml, the merge queue's verdict). Its
`--install` step gives git an author, without which the tick can't write
its `_ci` records. With `ci.green.notify` (native #774) the tick also
posts `ci.red`, `ci.culprit`, `ci.stale` (after 6 hours with no green
commit) and `ci.green` to this project's CI alerts in Arugula, at
`ARUGULA_CI_NOTIFY_URL` and signed with `ARUGULA_CI_NOTIFY_KEY` (repository
secrets, from the project's Settings → CI alerts), which open, comment on
and close a native issue. A delivery that fails is a warning in the tick's
output and is sent again by the next tick. A check run is matched by name, so no other workflow
that runs on main's commits may have a job named like a required one, not
even one that's skipped there (binaries.yml's PR-only desktop-xvfb is
named `desktop-xvfb (pull request)` for that). `npx
@intentius/chant@0.124.70 ci last-green` (after `git fetch --tags`) prints
the newest green commit, and `--lane server` (or `app`, `daemon`) the
newest of a lane's.

`.github/workflows/ci-red.yml` runs `scripts/ci-red` every hour and after
each `chant-ci-green` run, so a red main gets heard: when main has gone 6
hours (`ARUGULA_RED_HOURS`) without a green commit, when a commit gets a
`ci/revoked` tag, or at once when chant's record for main's newest decided
commit says red after its one retry (`chant ci list`, pinned like
chant-ci-green.yml's; the comment names the failed phase, job and run, and a
later one names the bisect's culprit; if chant can't be read the script logs
it and uses the tags alone), it opens an issue titled
"main is red", or comments on the open one, once per red stretch or
revocation; GitHub notifies the repo's watchers and anyone the
`ARUGULA_RED_MENTION` variable names. It closes the issue once main has a
green commit newer than everything it reported. `scripts/tests/ci-red.sh`
(`just test-scripts`) runs it with a fake gh.

chant's tick can say the same with `ci.stale` (chant#4678, `staleAfter` in
`ci.green.notify`), and that replaces the 6-hour timer once chant's events
reach Arugula's own issues (Arugula issue 774). Until then `scripts/ci-red`
keeps it.

The same workflow runs `scripts/ci-nightly-red` for the scheduled
workflows (forges-nightly, macos-vm, macos-intel, testnet-break,
perf-nightly, rare-nightly), which ci/green doesn't count: one issue per workflow,
"nightly is red: WORKFLOW", opened when its newest scheduled run on main
failed, commented on once per failed run, and closed when one passes. A
newer successful manual run (`workflow_dispatch`) on main also clears the
alert if it tests the failed commit or a descendant. Only the newest
completed manual run counts: an older success, a run on another branch or
older code, and a failed or cancelled manual run can't dismiss the alert.
The monitor needs main's full Git history to check ancestry (ci-red.yml
already checks it out).
The newest run that passed or failed counts: a newer cancelled or skipped
one says nothing either way. `ARUGULA_NIGHTLY_EVENT` counts another
event's runs instead of the scheduled ones: the cloud repo's
`nightly-red.yml` watches its `testnet-green` (run on `workflow_run`) that
way.
`scripts/tests/ci-nightly-red.sh` runs it with a fake gh.

`scripts/ci-velocity` says how the merge queue is doing, so a change to CI
can be judged by its numbers (Arugula issue
https://app.arugula.io/issues/iss_9c80206ca3fd4fc3a53122efb137311a). Over a
window (the last 7 days by default; `--since 2026-11-10`, `--since 14d`,
`--until 2026-11-12`) it reads, with `gh api` and `GH_TOKEN`:

- check.yml's merge_group runs: how many, passed, failed and cancelled, the
  failure rate (failed over passed and failed: a cancelled group was dropped
  for a failure ahead of it), and the median and p90 wall time;
- time to merge: each pull request merged in the window, from its first
  `added_to_merge_queue` timeline event to its merge, median and p90 (one
  merged without the queue is counted apart);
- each failed group's first failing job (the one that finished first, a
  matrix's shards as one name), as a share of the failures.

It prints a markdown table, or `--json`. `--repo` and `--workflow` point it
at another repository. `--event pull_request` is for one with no merge queue,
such as arugula-salad/cloud, which squash-merges a pull request once
check.yml's `green` passes (Arugula issue
https://app.arugula.io/issues/iss_ca45835d47a2a200b1120a4340f98b05): the
same numbers from check.yml's pull_request runs, and time to merge from a
pull request's last ready-for-review (its creation if it was never a draft)
to its merge. The table's heading names the repo and the event, and its rows
read as the queue's do. Percentiles are nearest rank. `scripts/tests/ci-velocity.sh` (`just test-scripts`) runs it against
recorded API answers (`scripts/tests/ci-velocity/`) through a fake gh.

The Rust tests run under cargo-nextest (`.config/nextest.toml`): each in
its own process and all at once, `ssh.rs` and `reboot.rs` one at a time
(the test stack). CI's profile (`NEXTEST_PROFILE=ci`) retries a failure
once and reports a test that passes the second time as flaky; so does
Playwright under CI (`retries: 1` in `web/playwright.config.ts`). A test
that keeps failing both tries goes in the [quarantine](#quarantine).

geek needs Docker (the testnet, `ssh.rs` in `just test`, and the
container `just desktop-xvfb` runs in): without it the run fails. To run one shard's specs locally, in `web/`:
`E2E_SET=rest pnpm exec playwright test $(E2E_SET=rest node scripts/e2e-shard.mjs 2 6)`. `just browsers` installs Playwright's browsers (with their
system libraries on Linux, if sudo needs no password; otherwise run `sudo
pnpm exec playwright install-deps` in `web/` once). See
[development.md](development.md) for the runners.

Not tests, but useful while working: `just dev` (a separate daemon on 7682
and Vite on 5173), `just fake-fleet` (three throwaway daemons with
scripted work on 7730-7732, for the swarm; by hand the page reaches only
workstation's daemon, since several daemons on one machine share a page
in tests only) and `just screenshots` (the
site's images, from a scripted session, into a checkout of
arugula-salad/site).

## Quarantine

A test that fails on both tries on unrelated commits turns main red for
everyone. Until someone fixes it, it can go in chant's quarantine,
`ci.green.quarantine` in `chant.workspace.json` (chant's docs: `chant ci`,
"Quarantine"): CI's runs leave it out, and
`.github/workflows/quarantine-nightly.yml` runs the quarantined tests
alone every night, where a red run says one still fails. That run gates
nothing. `chant ci quarantine report` there lists each test that passed,
in the run's summary, so someone can check its issue and take it out.
Once `ci.green.notify` is set it also sends `ci.quarantine-passed`. `just
test` and `just e2e` on your own machine still run them with the rest.

Each entry is under its phase and names the test, the issue that tracks
the fix, the last day it stays out (`until`, UTC, at most `maxDays`, 14,
from today) and why. Without entries there's no `quarantine` key at all,
since chant refuses an empty one:

```json
"quarantine": {
  "maxDays": 14,
  "phases": {
    "test": [
      { "test": "ssh::ssh_installs_runs_forwards_the_agent_pushes_and_saved_hosts_work", "issue": "1234", "until": "2026-11-10", "why": "Fails twice on unrelated commits (2ac1e89ba, c2b452072)." }
    ],
    "e2e": [
      { "file": "chat-control.spec.ts", "test": "polish: ↑ edits the last message and Esc cancels, ...", "issue": "1235", "until": "2026-11-10", "why": "..." }
    ]
  }
}
```

A Rust test goes under `test` and is named without its binary id: the
name nextest prints after the binary (`ssh::...`). Every nextest run in CI
leaves out the test phase's entries, on Linux, macOS and
Windows: `just test-run` under CI's
profile, and windows.yml, pass `chant ci quarantine filter --phase test
--runner nextest` as `-E`, through `scripts/chant`, which runs the pinned
chant. Name tests without binary ids, since nextest refuses a binary id
that isn't in the workspace it runs. A
spec goes under `e2e`, with `file` its path from `web/e2e` and `test` its
title. Playwright's config asks chant for the e2e phase's pattern under
`CI` and leaves those out (`grepInvert`); `E2E_QUARANTINED=1` runs only
them. Don't quarantine a test in a serial spec (`describe.configure` mode
`"serial"`): its later tests depend on it. Fix it, or make its timing
report-only through `web/e2e/timing.ts`. To take one out, delete its
entry.

A test that ejects merge groups is put forward for it the same day:
`.github/workflows/flaky-quarantine.yml` runs `scripts/flaky-quarantine.mjs`
every hour. When one test (a spec's file and title, or a Rust test's name)
failed the queue's verdict in two groups within a day, for two different
pull requests that both merged later, and neither group was stacked on the
other in the queue, it files a native issue labelled `flaky` through the
project's CI alerts (a `ci.flaky` event) and opens a pull request adding
the entry, until 14 days out, that names it. A person merges that pull
request, or closes it to keep the test in: its branch,
`quarantine-<hash>`, then keeps the script from opening another. It leaves
a test in a serial spec alone, with a warning. Run it by hand with
`replay` (FROM..TO) to see what it would have quarantined, hour by hour;
`ARUGULA_QUARANTINE=off` (a repository variable) turns it off.

`just quarantine`, in `just test-scripts` and so in lint, runs `chant ci
quarantine check`, which fails when an entry is past its `until` or more
than 14 days out, and fails on a Rust test named with its binary id. The
test phase's filter fails the same way, so an expired quarantine turns
lint and the phase's jobs red: fix the test and delete the entry, or
delete the test. A new `until` needs a reason in the issue.

## The daemon's integration tests

`crates/arugulad/tests/integration/` starts `arugulad` (`CARGO_BIN_EXE_arugulad`)
through `crates/testkit`, then drive it over its Unix socket and HTTP API.

```rust
use arugula_testkit::{Daemon, arugulad};

let d = arugulad!("api").env("PS1", "$ ").no_provider().start();
let pane = d.post("/api/run", json!({"command": "exit 4"}))["pane"].as_u64().unwrap();
assert_eq!(d.get(&format!("/api/panes/{pane}/wait?until=exit&timeout=10"))["code"], 4);
d.wait_for("its history", || d.get(&format!("/api/history?pane={pane}"))[0]["exit"] == 4);
```

`arugulad!(tag)` gives a `Builder` for the test's own daemon binary. Every
daemon it starts gets `--listen 127.0.0.1:0`, `--no-manager-env`,
`--shell "bash --norc --noprofile"` (`.shell()` or `.default_shell()` to
change it), a short state dir under the temp dir named after the tag
(`.state_dir()` for one of the test's own), and no `NOTIFY_SOCKET`; its
output goes nowhere. The rest is the test's to say:

- `.record(dir)` saves the client fixtures its sessions record, and
  `.home_in_state()` gives it a `$HOME` (and XDG dirs) in its state dir
  ([Client fixtures](#client-fixtures)).
- `.arg()`, `.args()`; `.no_provider()` and `.no_tailscale()` keep this host's
  sandbox provider (`LOAM_API_URL`) and tailscaled out of it; `.block_listen()` adds
  `--block-listen 127.0.0.1:0`.
- `.env()`, `.envs()`, `.env_remove()`, and `.path()` for its `PATH`, so a
  test can keep it from finding something installed on this machine (chant,
  say). `ARUGULA_CHANT` is empty by default, so no test daemon reads the
  host's agent config with `chant audit --agents`; a test that wants an
  inventory sets it to a stand-in.
- `.wait_secs()`: how long `wait_for` waits (15 s by default).
- `.start()` runs it as a child of the test; `.service()` as a transient
  systemd user service (FD store and scopes as in production), or `None`,
  saying so, without a user manager (`user_manager()`; a failure instead
  with `ARUGULA_REQUIRE_SYSTEMD=1`, as in CI).

`start()` returns once the daemon answers on its socket and ports, and
panics if it exits first. A `Daemon` has its `port`, `block_port` and
`state` dir, and:

- `raw`, `get`, `post`: requests over the socket (the owner's, so no
  credential); `tcp`: one over TCP with exactly the headers given; `ws`: a
  WebSocket request with the local token; `token`, `bearer`, `url`, `sock`.
  A request with no answer in 90 s (plus the `timeout=` it asks the daemon
  to wait) fails naming itself, with the end of the daemon's log
  (`state/daemon.log`, where its output goes), rather than hanging until
  nextest's timeout says nothing (#2035).
- `wait_for(what, f)`, and `arugula_testkit::wait_for` with a timeout of
  its own.
- `stop` (SIGTERM, as systemd stops it), `kill` (SIGKILL), `signal`, then
  `start` to bring it back on the same ports and state; `restart_service`
  and `unit` for a service.

Dropping it kills it, kills what its panes left running and removes its
state dir (#35, #68). With `ARUGULA_KEEP_TEST_STATE=1` the dir stays and
its path is printed. A file that needs more (deleting machines it made,
stopping the code-servers it started) wraps the `Daemon` in a struct of its
own with a `Drop` that does that first, as `editors.rs` does.

Also in the crate: `fixture`, recording and replaying [client
fixtures](#client-fixtures); `listen`, which reads the port a daemon took from
`state/listen` (don't pick a free port yourself and pass it in: it can be
taken before the daemon binds it, #66); `strays`, the cleanup above; and
`Scratch`, a temp dir removed on drop. `crates/arugulad/tests/integration/agentd/` builds
on it for agent block tests: a sessions dir for the fake agent, and helpers
to open blocks and wait on them.

A test that runs the `arugula` CLI gets it from `arugula_cli!()`, never
`target/debug/arugula`: any `cargo build` (another test's too) replaces that
file, and a test that ran it then found nothing there (#2034).
`arugula_cli!()` builds the CLI under a lock and gives this test process its
own link to it, removed when the process exits.

### Waiting

Waiting on something that takes as long as the machine is busy (a flood
of output, a build): stop it or wait for its end, never sleep a fixed time
and hope, and make deadlines failure limits that are generous (tens of
seconds) rather than waits. A reader that has to keep up with a flood
does as little per line as it can and lets its own timeouts expire while
lines keep coming. A test of a paused pane once failed under a load
average of 30 because a fixed 40 MB flood was still running after
`continue`; run `yes` until the pane pauses, send ^C and wait for the
prompt in a capture.

The same goes for a step that has to have happened before the next one
makes sense: wait for the daemon to say it happened. Before a ^C, wait
until the pane's `current` command is the one you ran (typed isn't
running: a ^C while bash expands PS0 cancels the line with no command
end, `mcp.rs`). Before drawing an agent's next screen, wait until
`/api/panes/N/detection` shows the last one (`api.rs`). Something that
should be busy for a while runs until the test stops it, not for a fixed
time (`summaries.rs`). Two requests alike in the same millisecond carry a
nonce, or control takes the second for a replay (`forge_wire.rs`). The
first of these turned up a daemon bug: a pane read its agent's screen
only when no command had come for a whole tick, so polling more often
than that kept the screen from being read at all.

Two connections don't keep each other's order: in `team-answers.spec.ts`
the owner's trust grant goes over one and the teammate's follow-up over
another, so the spec waits for the pane's `trusted` before sending (#258).
A shell command that has to pause until the test is ready waits for a
file the test creates (`reattach.spec.ts`), not for a `sleep`: 2000 runs
of `sleep 0.0005` took 17 s on a Mac.

### Standing permission rules

Standing permission rules (#166) are tested in `agents.rs`
(`standing_rules_outlive_the_block_that_made_them`: a `cwd` rule answers a
new block below that directory and not one elsewhere, an `everywhere`
prefix rule allows its command with arguments but not `cargo testify` or
`cargo test; rm`, the rules survive a restart in `rules.json`, and
forgetting one brings the card back), in `rules.rs`'s unit tests (matching,
prefixes, the file) and in `web/e2e/agents.spec.ts` (*From now on…* on a
card, a second block that never asks, and *Permission rules…* in the
session menu forgetting it). The browser test clears the rules first: the
suite's daemon keeps them between specs.

### The fakes

- `fake_acp.py`: an ACP agent, standing in for Claude Code's adapter.
- `fake_claude.py`: Claude Code talking to its IDE (M28), as S17 recorded it.
- `crates/vt/fixtures/agents/replay.py`: Claude Code or Codex in a
  terminal, played back from a recording ([below](#the-replay-agent)).
- `fake_mcp.py`: an MCP server whose tools ask the user through elicitation.
- `fake_code_server.py`: code-server (M27).
- Fakes inside the test files themselves: control's relay socket and GitHub App token endpoint, GitHub and Forgejo
  with stand-in `gh` and `tea` (`forge_live.rs`).

## The replay agent

Agents in terminal panes (screen detection #145, `send --wait` #147,
resuming a conversation #146) are tested against recordings of real
sessions, played back in a pane with their timing.

Recordings live in `crates/vt/fixtures/agents/*.cast`: asciicast v2, a
JSON header line and then `[seconds, kind, text]` events, where `o` is
output, `i` is what was typed, `r` is the window resized (`70x24`), and `m`
is a marker naming the state the screen shows at that point (`working`,
`blocked`, `idle`). `record.py claude_prompt_redraw` resizes Claude Code
three times at a permission prompt (Arugula #2406); the replay agent
passes resizes over, as it can't resize its pane. `record.py
claude_two_prompts` has it run two commands at once, so answering the
first prompt puts the second straight up (Arugula #2407);
`agent_screens.rs` plays it as recorded, again with nothing working
between the two, and again stopped partway through redrawing the first
prompt, so the first look reads it half drawn (Arugula #2409).
`record.py claude_turn` makes one from the real `claude` (it needs
`pip install pyte`): a pty at 80x24, a new scratch git repo under `/tmp`,
none of your settings or hooks (`--setting-sources project`), an
`arugula` on `PATH` that does nothing, typing each step once the screen
shows what it waits for. It replaces `$HOME`, your user name and emails,
and removes the conversation it left in your Claude Code. Read the result
before checking it in. Codex isn't installed where these were made, so
`record.py codex_turn` draws Codex from the captured screens in
`fixtures/screens/` and says so in its header.

`replay.py` plays one. A test installs it with `Replay::install(dir,
"claude", "claude_turn")` (`crates/arugulad/tests/integration/replay/`), which copies it
to `dir/claude` with the recording beside it as `dir/claude.cast`, so the
daemon sees a program named `claude` and reads its screen as Claude
Code's (`$ARUGULA_REPLAY` names another recording). Where the recording
has input it waits for the same last key (Enter, Ctrl-O, an arrow), so the
test drives it with `send` and `keys` as a person would. Each marker it
reaches goes to `dir/claude.log`, and `Replay::reached("m blocked", 2)`
waits for one rather than sleeping. `$ARUGULA_REPLAY_SPEED` plays it
faster, and `$ARUGULA_REPLAY_PAUSE=working=6` stops six silent seconds at
the first `working` marker (a long think).

It is also the stub `claude` for #146. Every start appends its argv,
working directory and pane to `dir/claude.argv` (`Replay::starts()`), so a
test sees `["--resume", "<id>"]` arrive in the right pane. With
`$ARUGULA_REPLAY_CONFIG` set to the test's own `CLAUDE_CONFIG_DIR`, it
keeps Claude Code's records of a conversation there:
`sessions/<pid>.json` while it runs, and a transcript under `projects/`.
The id is `--resume`'s, else `$ARUGULA_REPLAY_SESSION`, else a new one,
and `--resume` with no transcript fails as Claude Code does. It never
writes to the real `CLAUDE_CONFIG_DIR`.

Where they're used: `crates/vt/src/detect/tests.rs` plays each recording
through the terminal and checks every marker; `agent_screens.rs` runs them
in a live pane with no hooks, checks going quiet changes nothing for an
agent whose screen is read, and has a stand-in chant print a recorded
`chant audit --agents` document to decide whose rules run; `prompt.rs` and `mcp.rs` prompt the replayed
Claude Code and wait; `resume.rs` stops and starts the daemon the way a
reboot does and checks each pane comes back in its own conversation, a
deleted transcript comes back as a shell that says so, and a session id
with shell metacharacters is never run.

The same against the real Claude Code is the `screen` entry of
`agents_real.rs` (`ARUGULA_REAL_AGENTS=screen`): no hooks, the approval
read off the screen, a prompt waited through, and a restart that resumes
the conversation. With `ANTHROPIC_API_KEY` set (CI's secret) it uses a
`CLAUDE_CONFIG_DIR` of its own; without, your login. It skips unless
asked.

## Fixtures

Recorded from real systems and checked in, so tests see real shapes:

| Where | What | Re-recording |
|---|---|---|
| `crates/vt/fixtures/` | raw PTY output of scripted sessions (`.bin`) and their sizes and resizes (`.json`) | `just fixtures [names]` (`record.py`) |
| `crates/vt/fixtures/screens/` | Claude Code and Codex screens, the title on the first line | by hand, from a real terminal or a recording |
| `crates/vt/fixtures/agents/` | Claude Code and Codex sessions with their timing, for the replay agent | `crates/vt/fixtures/agents/record.py NAME` |
| `crates/daemon/tests/fixtures/github`, `gitlab`, `forgejo` | API responses for real PRs and issues (from S23); `crates/forge-github`'s tests read the GitHub ones too | by hand, as in `archive/spikes:spikes/s23-forge/` |
| `crates/arugulad-agent/tests/fixtures/conversations/` | Claude Code transcripts, one per shape (S20) | by hand, as in `archive/spikes:spikes/s20-conversations/` |
| `crates/arugulad-agent/tests/fixtures/conversations/desktop/` | the Claude desktop app's Code tab session records (#81, #83), made up from the fields S20 saw | by hand |
| `crates/daemon/tests/fixtures/s13-*`, `s18-*` | Claude Code hook payloads | by hand |
| `crates/daemon/tests/fixtures/chant/` | chant output | by hand |
| `crates/daemon/tests/fixtures/chant/why/` | `graph --intent app/server.mjs --json` and `status local --json` (chant 0.108.1) over a workspace with a committed agent run, an uncommitted line, a decision and a held lease (#619) | `make.sh DIR CHANT OUT` beside them, with the chant from `web/e2e/fixtures/chant-why` |
| `crates/daemon/tests/fixtures/chant/audit-agents.json` | `chant audit --agents --scope system,user --format json` (chant 0.95.0), with only Claude Code configured | `chant audit --agents` with `HOME` a scratch dir holding only `.claude/CLAUDE.md` and `.claude/settings.json` |
| `crates/proto/fixtures/` | client fixtures: what a client and the daemon said to each other ([below](#client-fixtures)) | `just record-fixtures [names]` |
| `crates/proto/fixtures/releases/<version>/` | the client fixtures as each release shipped them | `just release` commits them to main after the tag; by hand, `just release-fixtures X.Y.Z` |
| `crates/e2e/fixtures/certs.json` | a machine's certificate and its join code (`interop fixtures`), for implementations without a Rust toolchain | `just e2e-vectors` |

Scrub anything personal or secret before checking a recording in;
`gitleaks` runs in CI.

## Client fixtures

Golden sessions recorded from a real daemon (#200), so a client can be
tested with no daemon or PTY, and the daemon can be tested against the
clients already released. Each is `crates/proto/fixtures/<name>.jsonl`:
a header line (`fixture`, `version`, `about`), then one event per line.

```json
{"t":3,"c":1,"from":"client","request":{"method":"POST","path":"/api/run","body":{"command":"echo fixture-run"}}}
{"t":5,"c":1,"from":"daemon","response":{"status":200,"type":"application/json","body":{"pane":2}}}
{"t":3,"c":2,"from":"client","open":"/ws"}
{"t":6,"c":2,"from":"daemon","msg":{"type":"pong","id":1}}
{"t":9,"c":2,"from":"daemon","frame":{"kind":"output","pane":1,"offset":131,"data":"fixture-attach\r\n"}}
```

`t` is milliseconds from the start, `c` the connection (one per HTTP
request, one per WebSocket). An event is a `request` and its `response`
(a JSON `body`, a `text` one, or `stream: true` followed by `line`s), an
`open`ed WebSocket, a `msg` (a control message) or `frame` (terminal
bytes, as text, or `hex` when they aren't UTF-8) either way, or a `close`.

What changes between runs is replaced when it's recorded
(`arugula_proto::fixture::Normalize`): the state dir, `$HOME`, the
socket, the temp dir, ports, the local token, this machine's name and your
user name become `<state>`, `<home>`, `<sock>`, `<tmp>`, `<port>`,
`<token>`, `<hostname>` and `<user>`; session names become `<session:N>`;
fields named like a token become `<token>`; and integers past 10^12
(times in ms or ns, a pane's epoch) become 0. Numbers stay numbers, so a
client still parses what it's sent. Output that gets shorter or longer
moves the pane's later offsets by as much. Pane, tab, session and client
ids are kept: a fresh daemon hands out the same ones.

| Fixture | What the client does |
|---|---|
| `attach` | views the first tab at 80x24 and attaches its pane as a terminal client does, types `echo fixture-attach`, resizes to 100x30, detaches |
| `run-capture` | `arugula run --wait 'echo fixture-run'`, then `arugula capture %2` |
| `events` | `arugula events -f` while `arugula run` runs a command, until it exits |

### Recording

`just record-fixtures [names]` runs `crates/testkit/src/bin/record-fixtures.rs`
against throwaway daemons, one per fixture, set up by
`arugula_testkit::fixture::daemon`: bash without rc files and `PS1='$ '`,
a `$HOME` in the state dir, no sandbox provider, tailscaled, Claude Code IDE or update
check. A test can record too: a builder with `.record(dir)` writes each
session it finishes.

```rust
let d = arugula_testkit::fixture::daemon(bin, "rec").record("crates/proto/fixtures").start();
arugula_testkit::fixture::ready(&d); // the first pane's prompt is up
let s = d.fixture("run-capture", "what it covers");
let pane = s.post("/api/run", json!({"command": "echo hi"}))["pane"].as_u64().unwrap();
let mut ws = s.ws();          // records what it sends and what comes
ws.until("hello", |m| m["type"] == "hello");
let events = s.stream("/api/events?follow=1");
s.finish();                   // writes run-capture.jsonl
```

A session talks to the daemon's TCP port with the local token, as a
client on the same machine does. Read the diff before checking a
re-recording in.

### Replaying against a client

`arugula-fixture-server FIXTURE [--listen ADDR] [--timeout SECS]`
(`cargo run -p arugula-proto --features fixture-server --bin
arugula-fixture-server -- attach`) serves a fixture's daemon side on a
port and prints its URL; in a Rust test, `arugula_proto::fixture::server::Server`
does the same in-process. What the daemon said goes out once everything the
client said before it in the recording has come. What the client sends
must match one of its next recorded steps, in any order among themselves:
a request or message matches when it has every field the recorded one had
(it may add more, and a placeholder matches anything), and typed bytes
match however the client splits them. `ping`, `ack` and `focus`, and a
repeat of a message already matched, pass anywhere; the recorder's own
pings needn't come. Anything else is unexpected: a 404, or an `error` and a
close on a WebSocket. When only the client's closes are left, the server
closes what's open (so `events -f` ends), and that counts as those closes.
It exits 0 when the fixture played out, 1 on anything unexpected and 2 if
steps were left at the timeout.

- The CLI: `crates/cli/tests/fixtures.rs` runs `arugula --host <url>`
  for `run --wait`, `capture` and `events -f`.

Another client (the desktop app, the web client, someone else's) can do
the same with the binary and no Rust in its tests.

### Replaying against the daemon

`crates/arugulad/tests/integration/client_fixtures.rs` sends each fixture's client side
to a fresh daemon (`arugula_testkit::fixture::replay`), with placeholders
put back to that daemon's values, and checks what comes back:

- a response's status is the same, and its body has the recorded shape
  (`arugula_proto::fixture::shape`): every recorded field is there with
  the same JSON type, `type`, `kind` and `op` are equal, other values may
  differ, `null` matches anything, and new fields are fine;
- each recorded message and streamed line arrives with that shape, in any
  order; `state`, `delta`, `block` and `notice` come as often as things
  change, so they're checked when one comes but not required, and a
  recorded `delta` may come as several that add up to it (the daemon
  sends what changed every 40 ms, so a slow shell splits one; #818);
- every word (three or more letters) of the recorded output shows up in the
  pane's output before the client's next step.

A field a released client relied on that's renamed, retyped or dropped
fails here, as does a message it waited for that no longer comes.

### Releases

Each daemon release copies the set to `crates/proto/fixtures/releases/<version>/`
on main: `just release` commits the tag's set there right after it pushes
the tag (the arugula-release deploy does it with the `arugula-io` App's
token), and skips it when main has it already. If main refuses that push,
the release stands and it says to run `just release-fixtures X.Y.Z` and
merge that; release.yml's `fixtures` job says so too in its summary
([development.md](development.md#releasing)).
`released_fixtures_still_play` replays the newest two releases' sets, so
a daemon change that breaks a client still out there fails before it
ships. Until the first release with fixtures, it says there are none.

### Crypto vectors

`crates/e2e/fixtures/certs.json` is one run of `interop fixtures`: a
machine's certificate and its join code (the device certificates and the
trust Rust made of them went with device keys, #2334).
`crates/e2e/tests/vectors.rs` checks Rust still agrees
with it and `web/e2e-interop.ts` checks the browser's code does; another
implementation can check itself against the file alone. `just e2e-vectors`
makes a new set.

### Shared Doc links

`crates/daemon/tests/fixtures/docs/link-vector.json` is a shared Doc's
snapshot as the daemon seals it (#1066): a fixed key, id, version and
nonces, the parts in base64, and the manifest and assets they hold. A Rust
test (`docs/link.rs`) checks the encrypt path makes the file byte for byte
(`UPDATE_LINK_VECTOR=1` rewrites it) and opens it; `web/e2e/doc-link.spec.ts`
opens it with `web/src/shell/doc-link.ts`, the code the page behind a link runs, on
WebCrypto in Node, and checks that swapped parts, a part of another version
or link, a cut-off end and a wrong key don't open. The same spec reads
`web/dist/doc.html` and checks the page loads only the Doc renderer: no
client, telemetry, service worker or socket.

## Browser tests

`web/playwright.config.ts` makes the run's directories once and points the
daemons at them: a Claude directory, the IDE lock directory, agent
adapters that are `fake_acp.py`, and a stand-in npm. Daemons and control
take `--listen 127.0.0.1:0` and fake servers listen on port 0
(`web/e2e/ports.ts`), so a run reserves only `E2E_PORT` and two worktrees
can run the suite at once (#67). `web/e2e/helpers.ts` has the page
helpers (`open`, `ready`, `type`, `run`, `text`, ...).

`E2E_CHROMIUM=1` uses Playwright's Chromium instead of the system Chrome,
as CI does. With `CARGO_TARGET_DIR` set, `just e2e` links `target` to it,
since the specs run `../target/debug/*`.

Make temp directories in `beforeAll`, not at the top of a spec: Playwright
loads each spec in the runner as well as the worker (#62).
`E2E_DAEMON_LOG=<file>` keeps the test daemon's debug log, and
`E2E_CONTROL_LOG=1` shows control's output in the specs that start one
(`blocks-control.spec.ts`, `doc-share.spec.ts`).

The whole run shares one browser, and Playwright closes only the contexts
its `context` fixture made. A context a spec opens with
`browser.newContext()` stays open, its pages still connected and drawing,
through every spec after it, so later specs ran on a busier machine than
they do alone (#258). Every spec that uses `browser` has
`test.afterAll(closeContexts)` (from `helpers.ts`); a new one should too.

`a11y-shell.spec.ts` and `a11y-platform.spec.ts` (#401) run axe
(`@axe-core/playwright`, WCAG 2.0 to 2.2 at A and AA, target-size on) on
the main places of a machine's page and the platform page, at 1440 and
400 px, light and dark (`colorScheme` with the Appearance pick "System").
What a place already does wrong is listed in `web/e2e/a11y-known.json`,
each line with why; a violation not listed fails, and so does a listed one
that no longer turns up, so a fix takes its line out. `A11Y_DUMP=DIR` writes
each place's violations to DIR as JSON, to write lines from. The helpers
are in `web/e2e/a11y.ts`.

A check that should hold in Chrome and WebKit goes in a plain module both
projects' specs import, since a spec importing another spec registers its
tests twice. The command palette (#139) is the example:
`web/e2e/palette-steps.ts` holds the checks, `palette.spec.ts` runs them in
Chrome (desktop and a Pixel 7) and `palette.webkit.spec.ts` in WebKit
(Ctrl+Shift+P, Cmd+Shift+P, and an iPhone 13). They cover the chord
opening the palette from a focused terminal without the shell seeing it,
the palette listing exactly the pane menu's actions (submenu rows in
place; `menuItem` and `menuItems` in `web/e2e/helpers.ts` open the submenu
a row is in), running actions by
typing (split, a restart policy, move to a new tab, rename the tab through
a prompt), recent picks listed first, jumping to a tab, and the phone's
full-height sheet from the sheet's Commands button. Run them with:

```sh
cargo build -p arugulad && (cd web && pnpm run build)
cd web && pnpm exec playwright test e2e/palette.spec.ts e2e/palette.webkit.spec.ts
```

WebKit needs `pnpm exec playwright install webkit` once.

<a id="on-a-dev-box"></a>**On a dev box (Arugula #264).** A session on one of
this repo's hosted dev boxes runs the specs it wrote or changed itself,
one command for any number of them (paths under `web/`):

```sh
just e2e-spec e2e/hints.spec.ts
```

It installs the web dependencies if the checkout has none, builds the web
client and the binaries the specs run (into the checkout's `target/`, or
`CARGO_TARGET_DIR` with `target` linked to it), and runs Playwright on a
free port, so two sessions' runs don't collide on `E2E_PORT`. Arguments go
to Playwright as given, so `-g "two words"` is one pattern. The suite lock
stops a run, its whole process group, after `SUITE_LOCK_TIMEOUT` seconds
(900, from when it took the lock; exit 142), and a run waiting for it says
who holds it. The box's
setup (`packaging/hosted/examples/arugula-dev-setup.sh`) puts in what that
needs: python3, Playwright's Chromium with its system libraries in
`/opt/arugula/tools/ms-playwright` (`PLAYWRIGHT_BROWSERS_PATH`,
`E2E_CHROMIUM=1` in every session user's environment), and one suite lock
for the whole box (`ARUGULA_SUITE_LOCK_FILE=/opt/arugula/locks/suite.lock`):
the box's sessions share its 8 GiB, so a spec run (or a `just test`) waits
while another session's runs. Run the specs one at a time, never the whole
of `just e2e`. When the checkout's Playwright wants a Chromium newer than
the box's setup installed ("Executable doesn't exist"), install it for
yourself: `cd web && PLAYWRIGHT_BROWSERS_PATH=~/.cache/ms-playwright pnpm
exec playwright install chromium`, and run with that variable set.

### The page against released daemons

Control serves its newest page to every machine, and a machine runs
whatever it last updated to: 0.66.12's Docs page read a field 0.66.10's
rows didn't have and sat on "Reading this machine's Docs…" until each
machine updated (#615). `just e2e` runs the page and the daemon at the same
commit, so it can't see that. `just older-daemons` (#808) runs this
checkout's `web/dist` in front of released daemons: the oldest and the
newest daemon release of the last 30 days, the supported window (#807), or
the versions named (`just older-daemons 0.66.10 0.70.23`).
`scripts/older-daemons.mjs` downloads each from GitHub's releases for this
machine, checks it against the release's SHA256SUMS, and keeps it in
`~/.cache/arugula/older-daemons/`; it builds no daemon. Set `GH_TOKEN` if
GitHub's anonymous limit runs out.

`web/playwright.older.config.ts` makes a project per daemon, and
`web/e2e/older-daemon.ts` starts each with a state directory and a home of
its own, signs in by the link `arugula web` opens (0.42 has no page key),
and answers every request for one of the page's files from `web/dist`, so
the API and the socket reach the daemon as they would from control's page.
The specs (`web/e2e/*.older.ts`, which `just e2e` doesn't pick up) open
the panes, Docs, the swarm, the overview, both Agents tabs, the activity
drawer, and Settings with each machine dialog that reads the daemon's rows.
Each must show its content: not its loading state, not the note that it
failed to draw (`data-page-failed`), and nothing thrown. A page may instead
say the daemon is too old for it, which is the page coping. A run takes
about 20 seconds.

It doesn't cover control's page or the platform's against older daemons,
or `native/core`, which reaches a machine only through control's relay:
those are the cloud repository's to run.

### Spike: blocks through control (S27)

S27 (`spikes/s27-blocks/`, now on the `archive/spikes` branch) has its own
Playwright suite for #148 (blocks served from control's block domain, carried
to the daemon over Noise by a service worker). It isn't part of `just e2e`;
check the branch out in its own worktree and run it from the spike's directory:

```sh
git worktree add ../arugula-spikes archive/spikes
cd ../arugula-spikes/spikes/s27-blocks
pnpm test                   # builds s27 and the worker, then Chromium and WebKit
pnpm typecheck
./linux-webkit.sh [specs]   # WebKit on Linux in Playwright's container (Docker, Zig)
node safari/safari.ts       # real Safari via safaridriver; --ios for the Simulator
./webkitgtk.sh              # the same in the desktop app's WebKitGTK (Ubuntu 22.04, Docker)
./netem.sh                  # the latency spec with control, box and browser 20 ms apart (Docker)
```

Hostnames (`control.test`, `*.blocks.test`) go to 127.0.0.1 through a
CONNECT proxy the suite runs on 7753; everything else takes port 0. What
each spec checks:

| Spec | What |
|---|---|
| `basics` | the worker registers in a cross-site frame; pages, POSTs, redirects, a 3 MB download and a WebSocket go through it; control relays no plaintext; cookies; refused grants |
| `vite`, `next`, `code-server` | real dev servers: a save reloads (or hot-updates) the block; VS Code's workbench, a file and a webview |
| `latency` | per-request time, a parallel burst, a 10 MB download and first load, relayed, worker-direct and through the daemon's own block site |
| `lifecycle` | reloads (hard, in Chromium), a stopped worker, cleared storage, idle, grants expiring under an open block, control restarting, a skewed parent clock |

Measurements are appended to `.run/results.jsonl` with the load average.
`safari/safari.ts --print-setup` lists what a Mac needs first (sudo:
`safaridriver --enable`, the test certificate trusted, `/etc/hosts`).
Unattended in a tart VM: `testnet/macos/s27-safari.sh` (on the same
branch) for macOS Safari, and `just macos ios s27` with `ARUGULA_S27_DIR`
set to this directory for `--ios` in the iOS Simulator ([the tart
VM](#a-fresh-mac-the-tart-vm-harness); parked, #257).
`--driver playwright-webkit` checks the script itself without Safari.

## A new user's journeys

`web/e2e/journey-*.spec.ts` (#551) take the path a new user takes, and
check that the screen leads them along it, not only that each piece
works. Run them with `just journey` (or `just journey j2c` for one).

![The journeys as a metro map: each journey a coloured line through the steps it takes, from installing Arugula, through the first run, to two people working together](journey-map.svg)

Each journey is a line and each shared step a station. J1's whole first
run is shared by J2a, J2b and J2c, which run it for each person first. The
phone step is one every journey skips. This is the design alone, with no
runs behind it; `just journey-map` draws the same map from the newest runs,
coloured by how they went (below).

![The journeys' steps as a table: stations down the side, journeys across, each cell the step ids that journey takes at that station, with the steps that compare a code or fingerprint marked, then the parts of the product no journey reaches yet](journey-steps.svg)

The steps behind the map: each journey's step ids at each station (`STEPS`
in `web/e2e/journey/map.ts`), the ones where the person compares a code or
fingerprint between two screens marked (`COMPARED`), and under them what no
journey reaches yet (`UNCOVERED`). `just journey-map-doc` redraws both
files; run it after changing anything in `map.ts` (a station, a line, a
step, a compared step or a gap) and commit them, so a PR that changes a
journey shows the change.

| Journey | What |
|---|---|
| J1 | one person on the Mac app, from no account to a command in a terminal: Getting started's Cloud step, an account made from the machine's approval link, the machine added (one Add, #1003), the app signed in through the browser (one Allow, #758; no device, #1004), the app reopened |
| J2a | two friends, each through J1 first: one shares a session with the other (not a teammate) by their login, with no fingerprint to compare (their key is pinned on first use, #763), who accepts, finds the machine, asks to drive, is allowed, takes control and types; the owner sees it |
| J2b | the same through a team: a one-click invite, the owner's machine moved into the team with *Team …*, the friend driving it by role |
| J2c | the evening #551 audits: the owner's machine already in a team, a friend's second team, the team page's `arugulad join … --team` (not on the app's PATH, #550, and the machine is already in a team), *Team …*, sharing with the team, the Swarm, *+* on a teammate's machine |
| J3 | (#664, on a real Mac only, below) installs the app by hand from the site's steps, with Gatekeeper on and an older daemon (arugulad 0.26.1) already running: the app is notarized (#177), so macOS asks only its usual question for a download (*"Arugula" is an app downloaded from the Internet*), *Open*, and the app opens (no *Not Opened*, *Open Anyway* or password; no hang, #315); the app offers the daemon's update, and the pane keeps running |
| J4 | (#664, on a real Mac only, below) an agent installs over ssh: it reads docs.arugula.io/install/, runs its command, and then runs only commands it has read (the page, what they print, `--help`); one it would have to make up is unguided |
| J5 | (#664) won't read docs: Getting started from the first screen (no phone, no account), *Use Claude Code with Arugula*, *Start an agent…*, a task, the agent's question approved, its work shown |
| J6 | (#664) two people on one tailnet with no control: the owner shares a session to the other's tailnet login and sends the address Share shows; they watch, then drive once allowed; a third person on the same login gets the same role, and Share says the login is on two devices (#663). A stand-in for tailscaled answers WhoIs, and the others come in as `tailscale serve` passes a request on |

The rules, which are the point:

- Steps act only on what a person sees: roles, visible text, a tooltip.
  No `window.__arugula`, `data-*` hooks or API calls to act (the page's
  own hooks only to read a terminal's text, which is canvas). Codes and
  fingerprints are read off one screen and checked on the other. A
  journey that follows a link carrying a secret (a machine's approval
  link, #760) has none to check there; a typed code is still read off one
  screen and typed on the other.
  Commands run as the page printed them, in a shell whose PATH is what
  the app leaves (`~/.local/bin` with only `arugula` in it).
- Each person starts with an empty home and no account; control is the
  run's own, empty. GitHub is a fake that asks a first-time user to
  authorize the app, as the real one does.
- The app is emulated (`journey/app.ts`): only its native parts, each as
  `crates/desktop` does it (where links open, the window moving once the
  machine joins, the browser sign-in's loopback grant, the app's own
  sign-in page). Everything else is the real page, daemon and control.
  The real app in a VM is `testnet/macos/`.
- Each step names the prompt on screen that led to it. A step with none is
  *unguided*: the journey still takes it, so the whole path is drawn, and
  the run fails at the end. Steps that worked but confused (typing that
  did nothing, a dialog that hides a request) are noted as friction.
  Gaps already filed are listed in the spec (`j.finish({ step: "#551 …" })`):
  drawn, not failed on; the run says when one is fixed.
- Each J2 journey runs J1 for each person first, as its own report
  (`J2a-setup-sam`), so a signup failure can't hide a linking failure.

On a real Mac, `just macos journey` (`testnet/macos/journey-j2a.ts`) takes
J1, then J2a, in one VM. J1 is with the released app (its zip from the
`app-latest` release, what a new user downloads, unless
`ARUGULA_MACOS_APP_ZIP` says otherwise) in a fresh tart VM ([the tart VM](#a-fresh-mac-the-tart-vm-harness)): its own
launch agent and daemon, and the real Safari it opens links in. It
presses buttons and links by their visible names through System Events
and reads what they say; only the terminal's text comes from `arugula
capture`. Control and the fake GitHub run on the host, tunnelled into the
VM at the same loopback addresses; the daemon gets this control from
`ARUGULA_CONTROL` in the app's launch agent (the bundle signed again, ad
hoc as released), and the run stops before *Connect* if the app would
reach any other control. Its report is `J1-mac` (and the same steps again
as `J2a-mac-setup-sam`), with the Mac's screen at each step; a step's time
includes the accessibility reads (seconds each), so only one over 30 s
reads as slow. An unguided J1 step fails the run, as it did when J1 ran
alone.

J2a follows with Sam on the real app in the same VM and Riley a
friend on another computer, in a browser on the host (Chrome, through
Playwright) with an account made on control's page. Sam's steps press what
the Mac shows, Riley's what the page shows; the report is `J2a-mac`, with
each person's screen at their steps. Riley has no machine of their own
here, so after *Accept* the window shows Sam's: that step is led by the
screen, unlike J2a's.

`just macos journey-j3` (`testnet/macos/journey-j3.ts`) is J3: a fresh VM
with Gatekeeper turned back on (the base image turns it off, so no other
test meets it), an arugulad 0.26.1 installed and running a pane, and the
app's .dmg (the site's main download; `ARUGULA_J3_FROM=zip` for the .zip)
from app-latest, or `ARUGULA_MACOS_APP_ZIP`, marked as a browser marks a
download. Each step's prompt is the install page's sentence for it or the
dialog's own text. The app is notarized, so the one dialog expected is
`CoreServicesUIAgent`'s question for a download; the run prints its words
and stops if it says *Not Opened* or wants *Open Anyway*, or if no
window follows *Open* (#315's hang). Finder can't be scripted over ssh
there, so the app goes to Applications with `cp` from the mounted .dmg
(or `mv` from the unzipped .zip) and runs translocated, as one moved in
Terminal does; it is still quarantined, so Gatekeeper sees what it sees
after a Finder drag. Its report is `J3`.

`just macos journey-j4` (`testnet/macos/journey-j4.ts`) is J4, over ssh in
a fresh VM with no screen involved: the page's text and the commands its
code blocks carry, then the released install.sh. Its report is `J4`.

Every run ends with a report, in `web/journey-reports/` (newest run;
each run also under `history/`) and attached to the Playwright report:
`J1.html` has the totals (steps, wall time, switches between surfaces or
people, hand-offs between people, codes compared, commands typed), the
first step a newcomer gets stuck at with its screenshot, and every step
with its screenshot; `J1.svg` is the graph alone: one lane per person and
surface (app, browser, terminal, a message between people), steps top to
bottom, each annotated with what led to it or what went wrong. The
directory is in `web/.gitignore`. `JOURNEY_REPORT_DIR` puts it elsewhere.

`just journey-map` (also the end of `just journey`) puts every journey on
one page, `web/journey-reports/map.html` (and the map alone in `map.svg`),
from the newest reports there (the
real-Mac ones too): a metro map with each journey a line through the steps
it takes and each shared step a station (outlined in amber where a run noted
friction, red where a step was unguided), and a grid of which journey
reaches which part of the product, with the parts none reaches yet. A
journey with no report yet is drawn dashed. `web/e2e/journey/map.ts` maps
every step id to a station and stops when one has none, so a new or renamed
step needs a line there; stations are placed by hand in the same file.

## A device that approves things

Anything that waits for a person to approve it on a signed-in browser (a
daemon's `arugulad join`, a team's request) is approved in tests by
`web/fixtures/device.ts`. It's the web client's own code
(`web/src/shell/e2e`) without a page: it signs in through control's GitHub
sign-in (against the fake GitHub in `web/fixtures/fakes.ts`, which signs in
whoever it names), adds joins in one click, and reaches machines with
machine tokens, as the page does. It holds no device keys (#1007): what it
may reach is control's word.

```ts
import { Device } from "./fixtures/device.ts";

const me = await Device.signIn({ control, login: "alice" });
await me.approveJoin("ABCDE-FGHIJ.KLMN-PQRS-TVWX-YZ01"); // the whole code after #join=
const box = await me.waitOnline("box");          // control's directory
await me.roundTrip(box.id, "MARKER");            // echo through its first pane, over the relay
const sock = await me.connect(box.id);           // or an E2ESocket of your own
```

- `control` is control's public URL. When the test reaches it at another
  address (a container's), `via` maps one to the other:
  `{ "http://10.229.80.10:8080": "http://127.0.0.1:22980" }`.
- `machines()` is the account's own machines as the directory lists them;
  `api(path, body?)` is any other control call with the session.
- `save(file)` and `Device.load(file)` keep a signed-in browser between
  steps.

`web/fixtures/device-cli.ts` is the same from a shell or a Rust test, with
the session in a state file; each command prints one JSON object:

```sh
d() { node --experimental-strip-types web/fixtures/device-cli.ts --state /tmp/dev.json "$@"; }
d signin --control http://127.0.0.1:7690 --login alice   # {account, approved}
d approve ABCDE-FGHIJ.KLMN-PQRS-TVWX-YZ01                 # {device, name}
d devices                                                 # the account's machines: {devices: [{id, kind, name}]}
d online box 30                                           # wait up to 30s
d pane box MARKER                                         # round-trip through its first pane
d preview box 5173 --blocks blocks.localhost:24888 --to 127.0.0.1:24880
                         # M186: GET / of port 5173 in a browser block, through
                         # control's block origin and relay, as a block's frame does
```

`preview` needs control started with a block domain (on the testnet,
`ARUGULA_TESTNET_BLOCK_DOMAIN=blocks.localhost`). `*.localhost` resolves
to `::1`, so `--to` forwards it to control's published port. Given
`BLOCK:SITEKEY` and `--entry FILE` (a `hosted-entry`'s output) instead of
a port, it tries a block someone else opened, as an outsider would; the
daemon's refusal comes back as `{refused}`.

`approveJoin(…)` and `approve` take the whole code `arugulad join` or
`arugula login` prints after `#join=`: the code, a dot, and the machine's
secret (#760). With the secret, the approval carries the MAC the machine
checks, and it finishes without asking anything. With the code alone (an
older daemon or CLI prints no secret), `arugulad join --account
<fingerprint>` (and `arugula join --account`, and `arugula login
--account`) takes the account without asking; the fingerprint is what
`signin` printed. A machine that made a secret and gets an approval
without its MAC refuses unless `--account` names the account. A
one-click Add (a page with no device key, `ControlSession.addJoin`) needs
a MAC too, `oneClickMac` under the secret: control refuses one sent with
the code alone, and the machine checks it. A spec that adds a machine in
one click opens the whole link. `just
control-smoke` and the testnet's `control` claims pass both. `approve`
takes a CLI's code from `arugula login` as well as a daemon's.

## The desktop app's tests

M46's and M47's promises, each checked with nobody at the keyboard. Linux runs in a
container under Xvfb and Openbox with xdotool typing; macOS runs in a fresh
tart VM clone (`testnet/macos/vm.sh`) where System Events types into the
logged-in session over ssh.

| Claim | Linux (`just desktop-xvfb app CLAIM`) | macOS (`testnet/macos/desktop.sh CLAIM`) | A failure means |
|---|---|---|---|
| Chords reach the page | `keys`: Ctrl-W, T, N, Q, Tab, F1, F10, Alt-x arrive in a recording pane as bytes | `keys`: Ctrl-W, T, N, Q, Tab as bytes; Cmd-W closes the pane and not the window; Cmd-T opens a tab; Cmd-M leaves the app up; Cmd-H hides it and Cmd-Q quits it, the panes still running | a menu or the toolkit took a key the terminal needs |
| Tabs in the titlebar | `titlebar`: no decorations; dragging the bar moves the window; the bar's maximize and minimize work | `tabs`: Cmd-N opens a window as a native tab; with two and three tabs the page's bar starts below AppKit's tab bar, and Cmd-Shift-W back to one tab hides the strip (#323). `tray`: the tray's *This machine*, clicked three times, adds no window or tab | the window can't be moved or managed without the system's titlebar |
| App-supplied dragging (#316) | `bare`: a plain page with no drag markup at `ARUGULA_URL` moves by its top strip, not below it, and a double-click on the strip maximizes | `drag` (drag.js, CGEvents): the page's bar moves the window as before; a plain page with no drag markup moves by its top strip, not below it, and a double-click there zooms | a page from an older daemon leaves the window stuck |
| `arugula://` | `links`: a second launch with `arugula://open?cwd=DIR` opens a tab in DIR in the running app and shows it; `arugula://pane/%N` shows N | `links`: the same through `open URL` (the URL scheme in Info.plist) | links start a second app, or open nothing |
| Global hotkey | `hotkey`: off by default; on, Ctrl+Alt+Space hides the focused window and brings it back | `hotkey`: the same with Ctrl-Option-Space | |
| Service registration | (the systemd unit: `arugulad install`, unchanged) | `install`: the first start registers the launch agent through SMAppService, BTM lists it, the bundle's daemon answers the linked CLI, no second plist | the app runs a daemon that isn't the one Login Items shows, or two |
| Working pane, no terminal | | `install`: the .dmg installs, and a command typed into the window runs | |
| Panes outlive the app | | `restart`: the daemon's pids and panes are the same after the app restarts | |
| Right-click a folder (M47) | `nautilus`: with the packages' .desktop file and Nautilus extension, a right-click on a folder (and inside one) in Nautilus, *Open in Arugula*, opens a tab there in the running app and shows it | `finder`: the service is registered (`pbs`); a right-click on a folder in Finder, *New Arugula Tab Here*, opens a tab there; a `.command` file opened with the app runs in a new pane | the file manager's menu has no entry, or it starts a second app |
| Packages | `just desktop-packages ARCH`: .deb and .rpm install, libraries resolve, xdg-mime hands `arugula://` to the app, the .desktop file passes the link (`%u`) and has a New Tab action, the Nautilus extension is in place | `install` above | |
| A daemon too old for the app (#317) | `just desktop-xvfb stale`: a 0.8.0 stand-in (`old-daemon.py`, no protocol) installed as the service, stopped (`stopped`) or running (`running`): the app says 0.8.0 runs and 0.19.0 is needed, 0.8.0 still answers afterwards, and it served no page | (none since #534: every release below 0.19.0 is illogicald, which nothing runs) | the app shows an old daemon's page, or replaces a daemon (#392) |
| The platform page in the window (M157) | `just desktop-xvfb platform`: a stand-in control (`fake-control.py --pages`) at 127.0.0.1 says its platform page is 127.0.0.2 on the same port (outside the capability the daemon's own page gets, which names only its port); control's page goes there and it loads in the window, nothing in the browser; there `toggleMaximize()` and `minimize()` work (Openbox's state shows it), a drag on its top strip moves the window and a double-click maximizes it, a `target=_blank` link to it opens a window of ours and `close()` closes it; another host on its port, its host on another port, https, and a `target=_blank` link to another host go to the browser (`ARUGULA_OPEN_LOG`) and the window stays; with no `platform` in `/control.json` the same link goes to the browser; under the hub's `connect-src` on each page (so Tauri's IPC comes over postMessage, as in the app), both pages may ask `own_daemon`, and `own_open`/`own_send` reach the daemon's `/e2e` on loopback (Arugula #1861, #2400) | | the platform page opens in the browser, away from the shell, or its titlebar can't manage the window (#290), or a lookalike stays in the window, or the signed-in app can't reach its own machine but through the relay, where remote input off holds it to watching (#2400) |
| A first install's setup page (Arugula #2398) | `just desktop-xvfb first`: no daemon installed; the app installs the one it carries (`arugulad install`, under `packaging/desktop/xvfb/systemctl`), its page names arugulad and arugula, says Arugula is ready once the daemon answers and stays there; Next goes to Your work | | the setup page moves on by itself, or never says what it put on the machine |
| A signed-in app while control is down (Arugula #2433) | `just desktop-xvfb offline`: signed in to a stand-in control (`fake-control.py --pages`) that's stopped (refused) or answers 503 (`DIR/down`): launched, the window shows the daemon's own page with the notice "Can't reach Arugula's servers." (a test script in the page reports it, `ARUGULA_TEST_SCRIPT`), and goes to control's page by itself once control answers; control answering 503 while the app runs moves it to the daemon's page with the notice, and back; launched again while it's down, the window and a second launch's window open on the daemon's page with the notice, and both go back | | a signed-in app shows a blank window while control is down, or stays on this machine's page once control is back |
| A daemon older than the app's (#661) | | `stale-daemon.sh running stopped`, in one VM: arugulad 0.26.1 (`OLD=`) as its install script left it, running with a pane or stopped (installed again, with what the app and the first claim left removed): the app says it's older than its own and changes nothing unasked; Return (*Update arugulad*) updates it under its own agent to a newer release and the pane is the same process | the app keeps an old daemon with no word, or updates it unasked |
| Updates | | `update.sh`: 0.17.0 refuses a manifest signed with another key, then replaces itself with 0.17.1 and restarts; the new app carries a newer daemon and leaves the running one alone (#392); a running vim and a counting build carry on | |

`desktop.sh script` (install.sh `--app` from a published release, #318,
#319) isn't run by default and runs alone: it needs the fresh account
and an empty `/Applications`, which the other claims fill.

`update.sh` makes a throwaway updater key and builds the app twice with
it. The installed one carries a daemon one minor version older than the
tree's (built from a copy of the tree with only the version changed, kept
in `target/update-old`), so the new app carries a newer daemon than the
one running and must leave it alone (#392): the same process, at the same
version, with its panes.

Nautilus and Finder are driven as a person would: the mouse right-clicks
the folder (xdotool at the spot AT-SPI reports, under Xvfb; a CGEvent at
the row's position in the VM, since System Events' `AXShowMenu` opens no
menu on a Finder row), and the menu item is clicked through AT-SPI or
System Events. The VM sends Finder no Apple Events: those need a person
to allow them. The Xvfb image links `/usr/lib/libpython3.10.so.1.0`
because 22.04's arm64 `python3-nautilus` looks for it there (amd64's
looks in the right place).

The macOS app is copied in without
the quarantine flag: an ad-hoc signed download needs a person's
right-click > Open past Gatekeeper, which only a notarized build (#177)
removes.

## Tests that need something extra

### M49: the CLI through control

Three tests cover M49, from fastest to most faithful:

- `just control-smoke` (in `just test`, so in CI): `arugula login` on
  loopback, approved by the headless device, then `--host box` (direct, it
  has `--direct-url`) and `--host box2` (no URL, so relayed) each `run`,
  `ls` and `capture`, with the CLI's `ARUGULA_SOCK` pointing at no
  daemon. On both, `events --follow` and `tail --follow` must print while
  they're still running (#254: a streamed answer, in parts), and `attach`
  with a pipe for stdin types a command, sees its answer and detaches on
  Ctrl-]. `arugula-control`'s own `routing_wire` test checks the join
  and the signed requests (in the cloud's repository: `the_cli_joins`).
- `web/e2e/host-menu-control.spec.ts` (`just e2e`): a daemon joined by
  code (approved by the device) has *All your machines…* in its host menu,
  opening control's page; one that isn't joined doesn't.
- The testnet's `cli` claim (the cloud's `just testnet test cli`; Docker):
  the CLI on the bastion, with no daemon, logs in and reaches box-bare
  directly and box-systemd through the relay; on box-systemd it also
  follows events and a pane's output, and drives `attach` in a
  pty (`ssh -tt`, keys piped in with pauses). `team` reaches another
  account's machine: an owner (a second headless device, `devs FILE` in
  `testnet/test.sh`) makes a team and joins box-systemd to it, the CLI's
  account asks to join and is let in, and the CLI lists the box as the
  owner's, captures its pane and attaches to it as a team editor. Under
  `BREAK=1` the CLI has pinned another root for the owner's account, so the
  box is refused. Both are in the
  [SSH track's table](#the-ssh-tracks-tests) and
  [testnet/README.md](../testnet/README.md#claims). Beside another
  worktree's stack: `COMPOSE_PROJECT_NAME=illo-j
  ARUGULA_TESTNET_INNER_NET=10.229.85 ARUGULA_TESTNET_SSH_PORT=22955`
  (and, for the cloud's control profile, `ARUGULA_TESTNET_CONTROL_PORT`,
  `ARUGULA_TESTNET_FAKES_PORT` and `ARUGULA_TESTNET_GUEST_SSH_PORT`).

## Phones

The phone checks (#214 section 6) run as Playwright device contexts, with
no phone and no person. `web/e2e/phones.ts` has what they share:

- `pixel7` and `iphone`: context options (viewport, user agent, touch,
  mobile) from Playwright's Pixel 7 and iPhone 15. A Pixel 7 runs in
  Chrome. An iPhone runs in WebKit, either as a `*.webkit.spec.ts` file
  (the `webkit` project) or from a Chrome spec with `launchWebkit()`, which
  drops the project's `chrome` channel.
- `FakePush`: a web-push service on loopback. `subscription(name)` makes
  keys the service holds, so it can decrypt what the daemon sends (RFC
  8291, aes128gcm) and check its VAPID token (RFC 8292); `next(name, match)`
  waits for a decrypted payload, and `refused` lists anything it turned
  away. In Chrome, `stub(page, name)` (before the page loads) makes the
  page's `PushManager` hand out that subscription, so *Notify this device*
  subscribes to the fake service. WebKit in Playwright has no
  `PushManager` or `Notification`, so an iPhone test posts the
  subscription to `/api/push/subscribe` itself, as the page would.
- `deliver(context, page, payload)` hands a payload to the page's service
  worker over CDP and returns the notification's actions; `tap(context,
  tag, action)` dispatches a `notificationclick` on it (Chrome only).
- `daemon(state, args)`: a throwaway daemon on a port of its own.

`web/e2e/team-fixture.ts` has a local control with a fake GitHub sign-in,
people signed in on any browser context, and machines joined to it.

| Milestone | Spec | What runs |
|---|---|---|
| M11 | `changes.spec.ts` (Pixel 7), `changes.webkit.spec.ts` (iPhone) | Changes, a hunk's line, a live file block; a failed build's push through the fake service, and Rerun from the notification (Pixel 7) or Needs you (iPhone) |
| M16 | `mcp.spec.ts`, "watched from a phone" | an MCP client's build drawn live on a Pixel 7, Failed on its Needs you, fixed and rerun by the client |
| M27 | `editors.spec.ts` | an editor block opened from a Pixel 7 and from an iPhone, the file at its line on a warm server, timed against a 3 s budget (reported in the perf job's summary, not asserted) |
| M123 | `chat-control.spec.ts` (Chrome, one person on a Pixel 7) | control's chat on the platform page (M155): a team's flag turning it on, the rail's Chat opening the platform page, #general made there with a mention and a pane's quote in it, the other person's live copy with a chip that doesn't open for them, a pane's thread in the drawer on control's page with a pane quoted into it, read only by its machine's owner, a DM and #general written from the web and the phone with every daemon stopped, a mention's push and its tap's `#chat=<room>&msg=<n>` landing on the platform page. A local control (`team-fixture.ts`, `--platform-host app.localhost`), no Docker |
| M26, M30 | `team-swarm-phones.spec.ts` | two teammates' swarms on a Pixel 7 (Chrome's network emulation, 150 ms, 1.6 Mbit/s) and an iPhone: grouped by person, cards along the bottom, a rerun from the iPhone's card seen on the Pixel, a tile tap opening the pane; and a machine on another network behind netem (Docker, [below](#tests-that-need-docker)) |
| #963 | `doc.spec.ts` (Pixel 7), `doc.webkit.spec.ts` (iPhone) | a Doc's outline with every section's intent, then each fill appearing with no reload, on both; a script or `javascript:` link in a body staying text. The checks are `doc-steps.ts`'s |
| #964 | `doc-grammar.spec.ts` (no page), `doc.spec.ts`, `doc.webkit.spec.ts` | a Doc's charts and drawings: the daemon's validator and the web client's both run over `crates/daemon/tests/fixtures/docs/` (`expect.json` says what each must come to); a chart drawn as SVG, a drawing shown only through `<img>` (a script in one runs nowhere), a chart that can't be drawn saying why with its source, a viewer's page, the light theme and the dark, and a chart fence in a forge body staying code (`forge-github.spec.ts`) |
| #965 | `doc-grammar.spec.ts`, `doc.spec.ts`, `doc.webkit.spec.ts` | a Doc's pictures: `![alt](assets/<name>)` checked by the daemon and the web client over the same files (`expect.json` lists the Doc's assets); a PNG shown from a data: URL (control's CSP has no blob:, and none is made), fetched once per `name/rev`, a name written again shown with no reload, an `http://`, `data:` or `../` image staying text and never fetched, a viewer's page showing it, and the cache empty once the block is closed |
| #86 | `studio-phone.spec.ts` | a studio app from the template through the token API (a fake studio and box), `arugula studio login`, `hud share --role follower`, `arugula studio follower`, `arugula app`; a question answered from a Pixel 7 and a gate approved from an iPhone, with hud told who |
| Arugula #85 | `agent-images.spec.ts`, `agents.spec.ts` | an agent block's kept images (M71) from data: URLs, not blob: ones (control's page CSP has no blob:): the preview and the transcript's picture loaded (`naturalWidth`), a viewer's page showing it (reading one is a viewer's call) and refused a send, a click showing it full size. The same through control's page, owner and viewer, is `agent-images-control.spec.ts` in the cloud repository, with the other specs that start a control |
| Arugula #869 | `doc-prototype.spec.ts` (desktop, Pixel 7), `doc.webkit.spec.ts` (iPhone, and WebKit at a desktop's size) | a Doc whose prototype is there before the page loads, switched to (and away and back): it runs, with no "tried to leave the page", though on a phone each switch moves its frame and loads it again, and each frame loads its page once (Arugula #947: WebKit loaded a `loading="lazy"` frame moved in from off the page twice); a prototype that navigates is still caught after that, also one that says it's ready itself first. The checks are `doc-steps.ts`'s |

Run one with `cd web && E2E_PORT=<port> pnpm exec playwright test
e2e/<spec>`; `editors.spec.ts` needs code-server, which its first test
downloads.

### Push opens the platform page (M156)

Push stays on the hub's app ("Push stays on the hub's app"): control's page,
installed on the phone, subscribes once, and its worker (`web/src/shell/sw.ts`)
shows chat pushes. With a platform page (`/control.json`'s `platform`), a tap
on a chat push opens `app.arugula.io/chat/<room>?msg=N` straight away (and a
Cloud tab's `/workspaces/<cw>/<cwc>`), signed in there by the hub's silent
hop (M152). Run on hosted control once `app.arugula.io` is live (M158), with
two accounts in one team with chat on: the phone's, and a computer's that
mentions it.

**iPhone** (iOS 17 or later; control's page added to the Home Screen and
opened from there, notifications allowed from its menu):
1. On the computer, in a channel the phone's account reads, write
   `@<them> M156 push test` (a mention pushes even in a muted room).
2. The push arrives on the locked phone, titled with the room. Tap it.
3. The installed app opens `app.arugula.io` in its in-app browser at that
   room, scrolled to the message and flashed; no sign-in screen (one
   redirect through `control.arugula.io/signin/platform` is all).
4. Reply from the phone; the computer has it over the live stream.
5. Close the in-app browser: back in the installed app as it was.
6. Again with the app killed first, and again after signing out on the
   phone's control page (step 3 then asks to sign in on control, and comes
   back to the room after).

**Android** (Chrome; control's page installed, notifications allowed): the
same six steps. The app opens the room in a Custom Tab, or Chrome itself
when Custom Tabs are off.

**If iOS can't land the person in the room, signed in and usable**, stop and
report with screenshots: the fallback is chat framed into the hub's app on the
phone only ("Push stays on the hub's app"), decided then.

The runs are written up on #1182.

## Tests that need Docker

Docker is required for these. Without it they fail, saying what to run;
they don't skip. Only `ARUGULA_SKIP_DOCKER=1` skips them, and each then
prints that it did not run. CI never sets it. The ones that use the test
stack recreate the boxes they use, so give each worktree its own stack
(`COMPOSE_PROJECT_NAME` and the `ARUGULA_TESTNET_*` ports,
[testnet/README.md](../testnet/README.md#conventions)).

| Test | Also needs | Run |
|---|---|---|
| the testnet's claims | nothing more | `just testnet up ssh`, `just testnet test ssh`, `just testnet break ssh`, `just testnet down`. CI runs `up ssh` and `test ssh` (rare-nightly.yml, every night and on a release candidate), and `break ssh` every night (`testnet-break.yml`). The `control` profile's claims are the cloud repository's, over this stack |
| `crates/arugulad/tests/integration/ssh.rs`, `reboot.rs` (in `just test`) | the box's static binaries (or `ARUGULA_SSH_BINARIES`); `reboot.rs` also node and Playwright's Chromium in `web/` (`cd web && pnpm install`) | `cargo test -p arugulad --test integration ssh::` (or `reboot::`); they bring the `ssh` profile up themselves when it isn't ready (healthy), and `just test-run` brings it up before the suite (`testnet/suite-up.sh`) |
| `testnet/measure-tailnet.sh` (S28) | the static binaries | `just testnet measure tailnet`; it brings the `tailnet` profile up itself |
| `team-swarm-phones.spec.ts`, "a machine on another network, behind netem" (in `just e2e`) | `just static <arch>`; it builds a small Debian image with `tc` and `socat`, names its container and network after `COMPOSE_PROJECT_NAME`, and removes them after | `just e2e` |
| `just desktop-xvfb` | podman or Docker | `just desktop-xvfb` |
| forges, two hosts, VS Code over Remote-SSH | see [below](#real-forges-two-hosts-vs-code-over-remote-ssh) | their own recipes |

What the stack-based tests guard is in [The SSH track's
tests](#the-ssh-tracks-tests).

### CI's images

The Docker Hub images these pull come from a
mirror on GHCR, `ghcr.io/arugula-salad/ci/<name>`, which is public, so a
pull needs no credentials. CI's runners start with an empty Docker and pull
anonymously. Docker Hub's anonymous limit (429 `toomanyrequests`) once
failed five of main's jobs in one run (2026-10-28).

- **What's mirrored.** [`.github/ci-images.txt`](../.github/ci-images.txt)
  lists it: the test stack's Debian, Postgres and Node,
  `test-platform-postgres`'s Postgres, the desktop build's Ubuntu, and the
  forges nightly's GitLab.
- **How it's named.** The compose files, Dockerfiles, Containerfile and
  recipes name each image as
  `${ARUGULA_IMAGES:-ghcr.io/arugula-salad/ci}/<name>`. Dockerfiles take it
  as a build arg, and compose passes it on.
- **Docker Hub instead.** `ARUGULA_IMAGES=docker.io` pulls the images from
  Docker Hub, for example to try a tag before it's mirrored.
- **How it refreshes.** `mirror-images.yml` copies each image with
  `crane copy`: every platform, with Docker Hub's digest. It runs weekly,
  by hand (`gh workflow run mirror-images.yml`), and on main when the list
  changes. It copies only images whose digest moved. Each run's summary
  records the digests, and the run fails if an anonymous pull of a mirrored
  image doesn't work.
- **Adding an image.** Add its Docker Hub name to the list and merge that
  first. Once the workflow has run on main, point the file that pulls it
  at the mirror.
- **A new package is private.** If the workflow's last step says so, make
  it public: the org's Packages → the package → Package settings → Change
  visibility. It's a setting on GitHub's site; there is no API for it.

One image is our own: the one check.yml's `e2e` shards and pull-request.yml's
`pr-e2e` run in (`container:`), so a shard downloads nothing from the
runners' Ubuntu mirror, which once held shards for hours fetching WebKit's
packages (https://app.arugula.io/issues/iss_db99400ba2c2d962bd012371678e2cb7).

- **What's in it.** [`packaging/ci-e2e/Dockerfile`](../packaging/ci-e2e/Dockerfile):
  Playwright's own image (`mcr.microsoft.com/playwright:v<version>-noble`,
  its browsers and their system packages), plus what
  `.github/actions/setup` would fetch (vim-tiny, libnss-myhostname, zstd,
  nvim, just, pnpm, Claude Code), python3, procps, sudo, and
  `/etc/arugula-ci/browser-deps`, which tells `just browsers` and the
  e2e-shard action to install no system packages. The jobs run it as
  `pwuser`, uid 1001, the runner's own.
- **How it's named.** `ghcr.io/arugula-salad/arugula-ci-e2e:<Playwright>-<hash>`:
  web's `@playwright/test` from `web/pnpm-lock.yaml`, and a hash of the
  Dockerfile with it. `scripts/ci-e2e-image ref` prints it.
- **How it's built.** Each run's `e2e-image` job
  (`.github/actions/e2e-image`) looks for the tag on GHCR, and builds and
  pushes it when it's missing, so bumping Playwright or editing the
  Dockerfile builds it once, in the first run that wants it. A fork's pull
  request can't push: if the image is new there, its shards run on the
  runner as before. A version the setup action pins (nvim, Claude Code)
  is pinned in the Dockerfile too; if they differ, the setup action
  installs its own, and the run still passes.
- **Public.** The jobs pull it with the run's token, but make the package
  public once (as above); the `e2e-image` job warns while it isn't.

### The test stack

[`testnet/`](../testnet/README.md) is a Docker Compose stack, one profile per
network shape, for what one host's loopback can't show: `ssh` (a bastion,
a bare box, a systemd box and a git server), `control` (`ssh`'s, plus
control and its fakes) and `tailnet` (headscale and two Tailscale nodes).
Its README has each container, the claims each profile checks (and how
`BREAK=1` breaks them), and how to run two stacks side by side.

### Real forges, two hosts, VS Code over Remote-SSH

These aren't part of `just check`: each has its own recipe.

| What | Run | Details |
|---|---|---|
| Forgejo and GitLab CE with two bot users and webhooks (#93, M36-M40) | `just forges up forgejo && just forges test forgejo`, the same with `gitlab` (3-5 minutes and 4 GB to start), `just forges down` | [testnet/forges/README.md](../testnet/forges/README.md) |
| M28 in real VS Code (downloaded by `@vscode/test-electron`) over Microsoft's Remote-SSH into a box running arugulad: a phone follows the cursor, a breakpoint is a card it continues, an edit is accepted from its rail | `just testnet-editors` (downloads VS Code, its server and Remote-SSH; on Linux it runs under `xvfb-run`) | [testnet/editors/README.md](../testnet/editors/README.md) |

The forge tests are `crates/arugulad/tests/integration/forges_real.rs`, marked
`#[ignore]` so `cargo test` doesn't need the containers;
`testnet/forges/test.sh` runs them with `--ignored` against the stack
`up.sh` started, and they fail if it isn't there. The other is a
Playwright spec (`web/e2e/editor-remote-ssh.spec.ts`) that brings its stack
up and down itself. A plain `just e2e` lists it as skipped, since it
belongs to its own recipe, which sets `ARUGULA_TESTNET_EDITORS=1`; with
that set and no Docker it fails.

#### The nightly job against github.com

`.github/workflows/forges-nightly.yml` runs every night and on demand
(never on pull requests): the Forgejo and GitLab tests above, and
`crates/arugulad/tests/integration/forges_github_real.rs` against github.com, which
covers #93's GitHub boxes (a review approved from the rail, a red Actions
check rerun, a box with no `gh` login reading through the App's
installation token and refusing writes, and the App's webhook poking the
block). Without its secrets the GitHub job passes with a notice naming
each one that's missing, and each test prints `SKIP <test>: not set: ...`.
It needs, in the repository's Actions settings:

| Name | Kind | What |
|---|---|---|
| `ARUGULA_GH_TEST_REPO` | variable | `org/repo` in a test organization: public, both bots can write, with `.github/workflows/arugula-red.yml` on its default branch (a job that fails on pushes to `red-*`) |
| `ARUGULA_GH_AUTHOR_TOKEN` | secret | the first bot's token: contents, pull requests, issues and actions, read and write, on that repository |
| `ARUGULA_GH_REVIEWER_TOKEN` | secret | the second bot's token, the same |
| `ARUGULA_GH_APP_ID` | variable | a test copy of Arugula's GitHub App (`arugula-forge-tests`), installed on the test organization, with its permissions (issues and pull requests read and write since M167, control-ops.md (in the cloud repo's docs/control-ops.md)) and pull request and issue comment events |
| `ARUGULA_GH_APP_PRIVATE_KEY` | secret | that App's private key (PEM) |

Control is stood in for in that test, and the App's deliveries are read
back through GitHub's API (a runner has no public URL), so control
checking GitHub's signature on a real delivery is not covered there.

## The SSH track's tests

S28 (#153), M51 (#154), M52 (#155) and M65 (#198) each promise something
about reaching a machine over ssh (plan-archive.md, "SSH track" and M65). The
tests below guard those promises, so when one fails, the table says which
promise broke.

The promises:

1. A box you can ssh into needs nothing set up first: the first `arugula
   --ssh box` command installs Arugula there and starts its daemon.
2. The daemon outlives the ssh login: a lingering systemd user service on
   Linux, and on macOS a launchd service for a user with no GUI session.
3. Only the owner's forwarded agent reaches panes, so `git push` from a
   pane works while the owner is attached with their agent, and not
   without it.
4. ssh is enough to join control (M52). Afterwards control reaches the box
   with ssh closed, and again after the box reboots, including from a
   phone.
5. A box that can't reach control is told so clearly, and stays reachable
   over `--ssh`.
6. A guest with only OpenSSH can watch or drive one pane, and nothing else
   (M65).

### What the stack stands for

Each container in [`testnet/`](../testnet/README.md#profiles) stands in for
a machine in those promises:

- `bastion`: a ProxyJump host in front of a private network. It's the only
  container the host can reach (`127.0.0.1:22922`).
- `box-bare`: a fresh machine. No Arugula, no state, no route out; it's
  reached only through the bastion, so anything installed on it arrived
  over ssh.
- `box-systemd`: a Linux server with systemd as PID 1, logind and polkit,
  for lingering. `docker restart` is its reboot: systemd shuts down
  cleanly and boots again, and its journal is kept.
- `git`: a forge's ssh git server, bare repositories behind `git-shell`.
  It knows only the client's key, and the boxes have no key of their own,
  so a push from a box can only have used a forwarded agent.
- `control` and `fakes` (the `control` profile, the cloud repository's
  testnet/compose.yaml over this one's): `arugula-control` with
  its relay, at a private address on the inner network that the boxes
  reach by dialing out, and fake GitHub, Stripe and Web Push.
  `web/fixtures/device-cli.ts` on the host is the person's phone or
  browser ([A device that approves things](#a-device-that-approves-things)),
  and `web/fixtures/m52-phones.ts` drives real phone pages (a Pixel 7 in
  Chrome, an iPhone in WebKit) against it.
- `headscale`, `ts-box` and `ts-client` (the `tailnet` profile): the
  tailnet path that S28 compares ssh against.

launchd needs a Mac, so it runs in the [tart VM](#a-fresh-mac-the-tart-vm-harness):
a user made with `sysadminctl` who has never logged in to the GUI and is
reached only over ssh.

### What each test guards

| Test | Closes | What it does | A failure means |
|---|---|---|---|
| `just testnet test ssh` (`login`, `jump`, `no-route`, `bare`, `bytes`, `agent`, `linger`) | the ground under #153 (S28) and #154 (M51) | checks the stack is the shape the other tests assume: the key and host keys work, ProxyJump works, box-bare has no route out and no Arugula, 1 MiB of random bytes cross ssh's stdio unchanged, a forwarded agent shows on the box and `git push` works with only that agent, and a user turns on lingering with no sudo | the environment changed, not arugula: read it before any other failure. `bare` fails on a box an earlier run installed on (`just testnet down` and `up`); `bytes` means the transport S28's bridge rides on isn't clean; `linger` means no Linux box could keep a daemon past logout without sudo |
| `crates/arugulad/tests/integration/ssh.rs` | #154 (M51): "an e2e test drives it against a local sshd"; `git push` uses the client's agent | on a recreated box-bare: the first `--ssh box-bare ls` installs and starts the daemon; `run` and `capture` a pane; the client's key shows in a pane while a client is attached; a `git push` from a pane reaches the git server; the same push with `ARUGULA_SSH_AGENT=no` is refused; the pane outlives the connection; a saved `ssh://box-bare` host works with `--host`, and an option as a destination (`ssh://-oProxyCommand=id`) is refused | promise 1 (no install or no daemon on a fresh box), promise 3 (the push failed with the agent, or worked without it, so panes see some other agent or none), promise 2 (the pane went with the connection), or the host list |
| `crates/arugulad/tests/integration/reboot.rs` | #26; M52's "the box survives a reboot" on Linux | installs over `--ssh` as a lingering user service, builds #26's session (splits, a nested directory, coloured output, every restart policy, a browser block, an agent block), then `docker restart` twice with nobody logged in; checks the daemon is up, the journal's "saved for shutdown" and "restored", layout, directories, scrollback with `── restored`, each pane by its policy, both blocks, and a headless web client (`web/reconnect-watch.ts`) reconnecting without a reload | promise 2 on Linux if the daemon isn't up after the restart (lingering, the user service); otherwise a restore regressed (#26), named by the assertion |
| `crates/arugulad/tests/integration/guest_ssh.rs`, `web/e2e/guest-ssh.spec.ts` | #198 (M65): the direct path and the pane menu entry | the system OpenSSH client as a guest against a dev daemon ([below](#guest-ssh-m65)) | promise 6; the test's name says which part (read-only, read-write, ending a session, refusals, the CLI) |
| `testnet/measure-tailnet.sh` (`just testnet measure tailnet`) | #153 (S28): the tailnet comparison | installs Arugula on ts-box over ssh from ts-client, checks both paths see the same panes, then times `arugula ls` and an 8 MiB `arugula export` over `--ssh` and over the tailnet | one path no longer reaches the daemon, or the two disagree about its panes. Slower numbers don't fail it: compare them with `spikes/s28-ssh/README.md` |
| `just macos launchd` | #153 (S28) and #155 (M52): jake-mini with no GUI session | in a fresh macOS VM, a user who never had a GUI session runs `arugulad install` over ssh: it installs the background agent, warns that it won't start after a reboot by itself, and the daemon and pane outlive the ssh session; `arugula --ssh` from the host starts it and passes the warning on; `install --system` survives a VM restart with nobody logged in, its pane restored; `uninstall` leaves nothing of either ([its claims](#the-tests)) | promise 2 on macOS: the install a Mac reached only over ssh gets, and what it says about reboots |

### What BREAK=1 proves

Every testnet claim, and `just macos launchd`, has a `BREAK=1` form that
breaks the one property the claim is about (each claim's breakage is in
[testnet/README.md](../testnet/README.md#claims)). `just testnet break
ssh` runs every claim that way and passes
only if each one fails. That shows a pass isn't vacuous: the claim can
see the thing it checks go wrong. For the SSH track that means:

- `agent`'s two checks (the key on the box, and the push) each fail with
  `ForwardAgent=no`, so a passing push used the forwarded agent and
  nothing else on the box.
- `relay` fails with polkit masked (no lingering), at the restart, so a
  passing `relay` proves the box came back by itself rather than through
  something the test left running.
- `unreachable` fails when the box joins a control it can reach, so the
  message check doesn't match just any failed join.
- `bare` fails with a stub `arugula` on the box, so a passing `bare`
  means the tests after it really start from nothing.

`BREAK=1` doesn't prove a claim covers the whole promise, only that it can
fail. The Rust tests have no `BREAK=1` form; they carry their own negative
case instead (`ssh.rs`'s push with `ARUGULA_SSH_AGENT=no`,
`guest_ssh.rs`'s wrong token and different host key).

### Guest ssh (M65)

`crates/arugulad/tests/integration/guest_ssh.rs` runs the system OpenSSH client
(`/usr/bin/ssh`, 8.5 or later for `KnownHostsCommand`) against a dev
daemon started with `--guest-ssh 127.0.0.1:0 --guest-ssh-host 127.0.0.1`.
Each guest is the command the daemon printed, run by `sh` on a
pseudo-terminal that is its controlling terminal (so a resize reaches ssh as
SIGWINCH), with only `-F /dev/null -o ConnectTimeout=5` added so the
runner's own ssh config stays out of it. Nothing adds `BatchMode`: the
command has to bring it, so a wrong token failing at once with no prompt
(#300) is the printed command's doing. They check:

- a read-only guest sees the screen and live output, its typing never
  reaches the pane, and a single-use token can't log in twice;
- a read-write guest types under its label (`/api/panes/N/drivers`),
  drives, sizes the pane (`stty size`), and holds off a second guest on the
  same reusable invite;
- revoking cuts a live guest off within a second or two, expiry ends a live
  session and refuses new logins, and closing the pane ends the session and
  its invite;
- a wrong token gets `Permission denied` with no prompt; a different host
  key in the command fails host-key verification before the token is sent
  (the invite stays unspent); `exec` is refused; the port closes once the
  last invite is gone;
- `arugula share --guest` prints a command that works, and `arugula
  guests` lists and revokes.

The relay path, through control's jump host, is the cloud repository's
`guest-hop` testnet claim.

Run them with `cargo test -p arugulad --test integration guest_ssh::`. They skip,
saying so, if there's no `ssh` on PATH. `web/e2e/guest-ssh.spec.ts`
covers *Invite over ssh…* in the pane menu (under *Share*), on desktop and phone viewports,
with the same system ssh (`pnpm exec playwright test e2e/guest-ssh.spec.ts`
in `web/`, after `cargo build -p arugulad` and `pnpm run build`).

### Not covered here

- **Tailscale SSH's check mode** (S28): it sends the user to an identity
  provider's login, so no test can answer whether its prompt shows in the
  client's terminal. It's in [By hand](#by-hand).
- **M53**, the desktop app over ssh: gated (plan-archive.md), no tests.

## A fresh Mac: the tart VM harness

macOS checks that need a whole Mac (a user who never logged in to the GUI,
real Safari, the desktop app) run in a throwaway macOS VM made with
[tart](https://tart.run), driven over ssh. No person and no window on the
host: everything with a GUI happens inside the VM, whose image logs `admin`
in to its own GUI session at boot. The scripts are in `testnet/macos/`.

```sh
just macos base              # make the base VM, once (about 30 GB)
just macos tools             # launchd, in a fresh VM
just macos launchd           # launchd with no GUI session (S28, M52)
just macos up | ssh CMD | down   # the VM by hand
```

`just macos <test>` builds the debug binaries first, then runs
`testnet/macos/test.sh <test>`. Each test clones a fresh VM, runs, and
deletes the clone (`KEEP=1` leaves it running for a look). `tools` is
launchd's claims in one VM (Safari's, which started a control, are the
cloud repository's `just macos-safari` now, on this harness).

`launchd` and `app` have a `BREAK=1` form that breaks what each
check is about, and every check must then fail, as in the testnet's
claims. `tools` takes no `BREAK`: run `launchd` alone for that.

Without tart, or without the base VM, every script fails and says what to
run; a test that didn't run isn't a pass. Only `ARUGULA_SKIP_MACOS_VM=1`
skips, and it prints that no VM test ran. They need an Apple silicon Mac,
about 35 GB free (about 60 GB more for `ios`'s Xcode base), and the network
for the images and the app's zip.

### Setup

- **tart.** `brew install cirruslabs/cli/tart`, or, while that tap's
  formula fails on current Homebrew, `tart.tar.gz` from its GitHub release
  (`tart.app` into `~/Applications`, `tart` on `PATH`).
- **The base image.** `just macos base` (`vm.sh base`) makes a local VM
  `arugula-macos-base` from `ghcr.io/cirruslabs/macos-tahoe-base:latest`
  (macOS 26.6, Safari, the Command Line Tools, no Xcode;
  `ARUGULA_MACOS_IMAGE` picks another), then empties tart's OCI cache
  (`tart prune --entries=caches`), so the disk holds one copy, about 30
  GB, not two. The base is never booted.
- **The Xcode base, for `ios` only.** `just macos base --xcode` makes a
  second base, `arugula-macos-xcode-base`, from
  `ghcr.io/cirruslabs/macos-tahoe-xcode:26.5` (the same macOS with Xcode 26
  and its iOS Simulator; `ARUGULA_MACOS_XCODE_IMAGE` picks another),
  pruned the same way. It's pinned to Xcode 26: `:latest` is Xcode 27,
  whose iOS 27 Simulator refuses safaridriver's sessions (below). `vm.sh up NAME --xcode`
  clones it. No other test uses it, so a Mac that never runs `ios` never
  pulls it.
- **Clones.** Every test VM is an APFS clone of the base (`tart clone`,
  nearly free on disk), booted headless (`tart run --no-graphics`). `up`
  puts the harness key (`testnet/macos/.state/`, ignored by git) into
  admin's `authorized_keys` through the tart guest agent; after that it's
  plain ssh as `admin` (whose password is `admin`, with passwordless sudo).
  `down` deletes the clone. Keep it to the base plus one running clone:
  macOS allows two VMs per host, and each clone grows as it's used.

### The tests

| Test | Checks | How |
|---|---|---|
| `launchd` (`install`, `logout`, `uninstall`, `ssh`, `system`, `reboot`, `system-uninstall`) | A user made with `sysadminctl`, who never had a GUI session and is reached only over ssh, runs `arugulad install`. With no GUI session that's the background agent (with one it's the usual GUI LaunchAgent, which this VM's `admin` has and `illo` never does): it installs, warns that the daemon won't start after a reboot by itself, and the daemon and a pane outlive the ssh session. `arugulad uninstall` leaves nothing behind. `arugula --ssh illo@vm ls` from the host starts the daemon there and passes the warning through. `arugulad install --system` switches to a LaunchDaemon cleanly; after a clean shutdown and `tart run`, with nobody logged in as them, the daemon is back with its pane's output; `arugulad uninstall` removes the LaunchDaemon too. | One VM, in that order. "Nothing behind" means no plist in `~/Library/LaunchAgents` or `/Library/LaunchDaemons`, no `arugulad` service in `gui/UID`, `user/UID` or `system`, and no `arugulad` process for the user. The user gets passwordless sudo before `system`, as an admin would have. `BREAK=1` boots the service out before install, logout, system and reboot, drops the `note:` line (install checks both), installs again after each uninstall, and has the daemon already running when the ssh check would start it. |

`ios` is parked: on the Xcode image's `:latest` (Xcode 27, iOS 27
runtime) the Simulator boots and safaridriver answers, but every session
is refused ("Could not find any session hosts"), with Remote Automation
on or off; an iOS 26.0 runtime downloaded into that image was refused the
same way (2026-10-05). The next try is a base from the Xcode 26 image,
the default now; it hasn't been run. No CI job runs it.

What they found (2026-10-05, macOS 26.6.2 in the VM):

- **launchd:** before 2026-10-04, `arugulad install` over ssh with no
  GUI session failed: there's no `gui/UID` domain until the user logs in
  to the GUI (`Bootstrap failed: 125: Domain does not support specified
  action`). A Background agent in `user/UID` installs without sudo and
  survives the logout, but not a restart: nothing loads it until that user
  logs in to the GUI again, and an ssh login doesn't. A LaunchDaemon with
  `UserName` survives both, with its panes restored. `arugulad install`
  now picks the Background agent when there's no GUI domain and says the
  restart caveat, and `--system` installs the LaunchDaemon (plan-archive.md, M52);
  every `launchd` check passes, and every one fails with `BREAK=1`.
- **A hard stop loses recent pane output.** `tart stop` on this image is
  a power cut (the guest doesn't shut down in time), and a pane made a
  few seconds before it came back with no output; panes saved at an
  earlier shutdown kept theirs. `vm.sh restart` now shuts the guest down
  first, as a person's restart does. Losing the last output on a power
  cut is expected, not checked.
- **Safari 26.6.2:** Ed25519 keys survive a reload, X25519 keys come back
  from IndexedDB as null, and the wrapped fallback works (verdict
  `wrapped`), as in Playwright's WebKit. The presigned invite passes.
- **The app (0.17.0):** every check passes.

### In CI: the macos-tart runner

`.github/workflows/macos-vm.yml` runs `just macos tools` nightly on main
and by hand (`gh workflow run macos-vm.yml`). It runs on jake-mini itself,
not in a runner VM: macOS VMs don't nest, and Apple allows two at a time,
which are this test's VM and the `macos-arm64` runner's. The runner is
home-cloud's `mac_runner` host slot (label `macos-tart`). It's in the
`macos-tart` runner group, which only `macos-vm.yml` on main may use, so a
pull request can't reach it; never give the workflow a `pull_request`
trigger. jake-mini has no Forgejo slot, which frees that VM for the test.

The job makes the base once and keeps it (about 30 GB), keeps its
`CARGO_TARGET_DIR` on the Mac between runs, and always ends with `vm.sh
down`. `app`, the desktop app's scripts (#317, #661) and `ios` (about 60 GB
more for the Xcode base) aren't in it yet. The Safari spec could also run
on the Mac's own Safari, without a VM, after a one-time `sudo safaridriver
--enable` there and with a GUI login.

What the VM can't check is under [By hand](#by-hand); what it could and
doesn't yet is under [Planned](#planned).

## Tests that skip without a secret

These skip without their secret, account or tool, and print `SKIP:` with
what's missing:

| Test | Needs |
|---|---|
| `agents_real.rs`, `swarm-real.spec.ts` | `ARUGULA_REAL_AGENTS=claude,codex,screen,...` (real agents; costs a few cents); `screen` uses `ANTHROPIC_API_KEY` when it's set, and VM agents `~/.config/arugula/claude-oauth-token` or `anthropic-key` |
| `mcp.spec.ts`, "the real Claude Code runs a build over MCP" | `ANTHROPIC_API_KEY` and `claude` on PATH (costs a few cents) |
| `forges_github_real.rs` | the test organization's variables and secrets ([the nightly job](#the-nightly-job-against-githubcom)) |
| `guest_ssh.rs`, `guest-ssh.spec.ts` | an `ssh` client on PATH |
| `scripts/macos-sign` in the release | the `APPLE_*` secrets (a Developer ID, #177); without them it says which is missing and leaves the ad-hoc signature, except on an `app-v*` tag, which it fails (#1647) |
| updater signatures and `latest.json` in the release | `TAURI_SIGNING_PRIVATE_KEY` (and its password), and the matching public key in `crates/desktop/tauri.conf.json` |

No test drives a real sandbox provider: the tests that did (VM panes
across a daemon restart and a real reboot, uploads and `fs` on a machine,
an agent block's MCP relay into a VM, and the VM halves of the picker,
Changes and editor specs) ran against a wispd on the machine and went with
the Sprites adapter. What covers the provider now: the loam adapter's unit
tests in `crates/arugulad-labs/src/loam.rs` against a fake loam (exec with
detach and reattach from a byte count, pausing and waking, the machine
going, `run`, files, services and port streams); the daemon's
`provider_tests` in `crates/daemon/src/lib.rs`, the `sandbox-providers`
gate over a fake adapter (opened on the running daemon when the flag turns
on, dropped when it turns off, a terminal refused at once with it off);
and `vm_layout.rs`, a saved VM pane restored by a daemon with no provider.
A live run against loam is for when loam has parity.

`workspace.spec.ts` and `changes-why.spec.ts` need the network on their
first run, to install the pinned chant. `workspace.spec.ts`'s graph test
(#620) needs behold: `ARUGULA_BEHOLD` (a command, such as
`node ~/src/behold/bin/behold.js`) or `behold` on `PATH`; without either it
skips.

## By hand

Only what no test can do:

- **A physical iPhone's Safari and keychain.** Playwright's WebKit with an
  iPhone context and real Safari in the VM cover the engine; nothing
  drives a real phone.
- **The Claude desktop app signed in (#81, #83).** It needs a real
  Anthropic account, so its Code tab session records are a fixture
  ([Fixtures](#fixtures)) and `conversations.rs` checks the daemon reads
  them where the app keeps them on each OS. What the app shows after
  Arugula continues or forks one of its sessions needs the signed-in app.
- **Gatekeeper on a downloaded app.** The VM's `app` test fetches the zip
  with curl, which sets no quarantine flag, so the first-launch prompt a
  browser download gets isn't covered (the app is ad hoc signed until
  #177).
- **Tailscale SSH's check mode** (S28): the check sends the user to an
  identity provider's login.
- **Publishing the VS Code extension** to the Marketplace and Open VSX
  (M28): a publisher account and a release step.
- **A Doc built by a real Claude Code (#963).** No `ANTHROPIC_API_KEY` in CI,
  and the permission prompts are Claude Code's own, so the proof that an
  agent can write a report without a prompt is a run. Before a PR that
  changes what an agent sees of Docs merges:
  1. Start a daemon of the branch, with a state directory and a port of
     its own, so it leaves the daily one alone:

     ```sh
     just web && cargo build -p arugulad -p arugula
     S=~/.local/state/arugula-doc-hand
     target/debug/arugulad --listen 127.0.0.1:7690 --state-dir $S
     ```

     Open `http://127.0.0.1:7690/`. In a pane there, put the branch's `arugula`
     first on `PATH` (`export PATH=$PWD/target/debug:$PATH`); the pane's
     `ARUGULA_SOCK` points it at this daemon.
  2. Run `arugula hooks install` (the default: no `--allow-acting`), and
     check `arugula hooks status` says `read` present.
  3. Start `claude` in the pane and ask: "Write a three-section report on
     this repository's tests as a Doc, filling one section at a time."
  4. Expect: no permission prompt anywhere (the pane or the phone's Needs
     you); a Doc block beside the pane with the three headings and their
     intents at once; each section's text appearing as it is written, with
     no reload; every section filled at the end. The same run in the desktop
     app (its window on this daemon) and on a phone.
  5. Keep the screenshots for the PR's description, not the repository
     ([Binaries](../AGENTS.md#binaries)).

- **A shared Doc on a phone and in a private window (#1066).** Playwright opens
  a link in a fresh context (`doc-share.spec.ts`), on a Pixel 7 profile too; it
  can't be a phone on a network of its own, or a second device with no account.
  Before a release that changes sharing:
  1. On a machine joined to the hosted control (or one of your own), with
     `docs` on, open a Doc with text, a chart, a drawing and a picture. From the
     phone, its block's menu: **Share link…**. The dialog shows the link and it
     is copied.
  2. Send the link to a laptop, and open it in a private window with no Arugula
     account. Expect the Doc in the system's light or dark, all four kinds of
     content, "Made with Arugula" under it, the leaf as the tab's icon, and
     nothing asking you to sign in. Paste the link in Slack or iMessage: the
     preview is "A shared Doc" with the site's card (#255; the spec checks
     the tags, not a real preview bot).
  3. On the phone, change a section and **Update shared copy**; reload the
     laptop's window: the new text, at the same address. **Unshare**; reload:
     "This Doc isn't shared any more".
  4. From the user menu or Settings, **Shared Docs…** lists it with its size and how
     often it was opened, **Copy link** while the machine is on, and **Unshare**.
  5. Keep the screenshots for the PR's description.

## Planned

Real gaps, each one automatable:

- **The iOS Simulator** (#257): `just macos ios` is written but parked
  ([above](#the-tests)); it needs a run on the Xcode 26 base, and S27's
  `--ios` with it.
- **More tart tests in CI** ([above](#in-ci-the-macos-tart-runner)):
  `tools` runs nightly; the desktop app's (`testnet/macos/desktop.sh`,
  `stale-daemon.sh`, #317, #661) are next.
- **Control checking GitHub's signature on a real webhook delivery**: it
  needs a URL github.com can reach.
- **Cursor's Remote-SSH and the Dev Containers extension** (M28).
- **More client fixtures** (#200): splits and tabs, `arugula attach`'s
  zoomed view, `--ssh` through `arugula bridge`, and the desktop app and
  web client against the fixture server.
