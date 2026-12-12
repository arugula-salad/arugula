# Working on Arugula

Arugula keeps terminals and agent sessions alive on a machine and lets you
reach them from a browser, a phone, the desktop app or a shell. One daemon,
`arugulad`, per machine owns the panes; every client attaches to it.

Building, running and releasing are in [docs/development.md](docs/development.md);
tests in [docs/testing.md](docs/testing.md); contributing in
[CONTRIBUTING.md](CONTRIBUTING.md). What each noun means and where its truth
lives is in [docs/data-model.md](docs/data-model.md): read it before adding a
noun or reusing a word.

## Size the work to the task

Match the effort to what was asked. A question, an investigation or a one-off
gets the smallest thing that answers it: no new tests, no pull request and no
full `just check` unless the task asks for them. New tests are for changes to
behaviour that ships, and then only for that behaviour, not the code around
it. When unsure, do the small version and say what you left out.

## Keeping up

[docs/capabilities/](docs/capabilities/README.md) has a record for each major
feature: where it runs, who owns its state and what proves it. Read the record
before tracing a feature from scratch, and trust it only as far as its
`verified_through` commit. You don't need to update a record in your PR: a
weekly agent keeps them. `just map` prints what the code and CI say now.

## Crates

Each has a `README.md` with where to start reading.

- `crates/core`: the multiplexer's state, independent of PTYs and networking:
  sessions, tabs, split trees, the intents that change them, the cell layout.
- `crates/proto`: the wire protocol and the HTTP API's types, shared by the
  daemon and every client.
- `crates/vt`: a pane's terminal state on libghostty-vt (`VtEngine`).
- `crates/e2e`: end-to-end encryption between client devices and daemons
  (Noise IK; design in [docs/control-e2e.md](docs/control-e2e.md)).
- `crates/mux`: `arugula-mux`, the daemon's core as a library: the mux task
  (`mux/`), panes, blocks and their registry (`block.rs`, `BlockKinds`), the
  access model (`acl`), history, the state directory (`store`), the pane's
  process helpers, `provider`, the shell integration and the files it can read
  (`fs`). The mux names no
  integration: no HTTP or MCP, and nothing the binary adds (agents, browsers,
  forges). The binary reaches it through `BlockKinds`, the traits in
  `mux/outside.rs`, `Config::at_exit` and `MuxHandle`; `just mux-guard` checks
  its dependency tree (see [its README](crates/mux/README.md)). Its `labs`
  feature is on when the daemon's is.
- `crates/daemon`: `arugulad-base`, the daemon as a library: the edge and
  the integrations around `arugula-mux`, wired together in `lib.rs`'s
  `main`. It's being split into feature crates (`arugulad-<area>`, #232),
  each named `arugulad…` so `RUST_LOG=arugulad=…` reaches it.
- `crates/arugulad-editor`: `arugulad-editor`, the editor server and
  Claude Code's IDE (`editor/`, `ide/`). The daemon reaches it only through
  `editors.rs` (the `Editors` and `Ide` traits); the binary registers it.
- `crates/arugulad-agent`: `arugulad-agent`, the agent and chat blocks (an
  ACP client) and the Claude Code conversations on this machine, with their
  operations. The daemon reaches it through `features.rs` (`KindsCx`),
  `mcp/registry.rs` and `agent/`'s `Agents`; the base keeps `agent/` (the
  agents and adapters, the hosted gate, pictures, the transcript, `Worn`).
- `crates/arugulad-mcp`: `arugulad-mcp`, MCP's server: `/mcp` and the VM
  pipe, the tool table and the tools' calls, `capabilities`, a cloud
  workspace's `POST /api/mcp/call` and a hosted session's server. The
  daemon reaches it through `mcp/`'s `Mcp`; the base keeps what the
  operations and the other crates share (`Call`, a tool's row, the
  registry), so none of them is built on this one.
- `crates/arugulad-control-tools`: `arugulad-control-tools`, MCP's tools for
  what lives in control (Cloud workspaces, linked repos, conversations,
  native issues, boards, runs, deploys, agent sessions), through
  `mcp/registry.rs` and its `ControlTools`. The base keeps reading a native
  issue (`mcp/issues.rs`), which `read_forge` does too.
- `crates/arugulad-docs`: `arugulad-docs`, Docs: the Doc block, its library
  and links, their operations and the `doc` MCP tool. The daemon reaches it
  through `features.rs`' hooks and `mcp/registry.rs`; who may share a Doc
  is said in the base (`doc_shares.rs`). Feature crates register through
  `features.rs`; the checks that need them all are the base's `whole`
  modules, run by the binary's tests (`whole_tests.rs`).
- `crates/arugulad-drivers`: `arugulad-drivers`, the deploy drivers the
  binary runs as programs of their own (`_planter`, `_apps-platform`,
  `_arugula-release`), through the base's subcommand registry
  (`subcommands.rs`).
- `crates/arugulad-forge`: `arugulad-forge`, the GitHub forge (PR and
  issue blocks, native issues, the platform's mirror, live updates). The
  daemon reaches it only through `forges.rs` (the `Forges` trait); the
  binary registers it with its `forge` feature. Labs' Forgejo and GitLab
  register into its `OtherForges`.
- `crates/arugulad-hosted`: `arugulad-hosted`, the daemon in a hosted
  workspace's box (enrolling, its setup and snapshots, `_reseed`, `_seal`).
  The base keeps `hosted/` (the `Hosted` trait it registers, the runs'
  grant check, closed agent blocks' archive, the enrollment's check).
- `crates/arugulad-invite`: `arugulad-invite`, inviting a person into a
  session: its operations, the invite card and MCP's `invite_person` and
  `read_invite`. The base keeps `invite.rs` (the agent header, the
  owner-only words, the `Hook` a card runs through).
- `crates/arugulad-review`: `arugulad-review`, the diff and file blocks;
  what they share (`Runner`, `Live`) stays in the base's `review/`.
- `crates/arugulad-work`: `arugulad-work`, the runs engine: a hosted
  machine's runs, deploys and agent sessions, their ledger, signed reports
  and logs. The daemon reaches it through `work.rs`' `Work`; the base's
  `work` keeps what others read without it (`printable`, the fenced ports,
  the session users and the sessions' ledger as it's read).
- `crates/arugulad-labs`: `arugulad-labs`, Labs (studio apps, chant
  workspaces, VMs, guest ssh, agent recipes and
  delegating, the Forgejo and GitLab forges). The daemon reaches it only
  through `lab_hooks.rs` (the `Hooks` trait, whose defaults are a build
  without Labs); its operations are `Handle<Labs>`. The binary registers it
  with its `labs` feature.
- `crates/arugulad`: `arugulad`, the binary on `arugulad-base`, which
  registers the feature crates, and the daemon's integration tests
  (`tests/integration/`; their fixtures stay in `crates/daemon/tests/`).
- `crates/cli`: `arugula`, the CLI. It doesn't link `arugula-vt`, so it
  builds without libghostty and Zig.
Control's hub and its platform aren't here: they're closed source, in
their own repository (arugula-salad/cloud), which builds against this one's
shared crates (`control-wire`, `core`, `e2e`, `proto`, `prices`,
`forge-github`) at a pinned commit. A change to those crates or to
`contract/` lands here first; the cloud moves its pin after. Agents with
access work there as described in its AGENTS.md.

- `crates/control-wire`: the enrolment, routing, relay, push and TURN messages
  between daemons and control (and the CLI's join), one type each, so both
  sides build from the same definition.
- `crates/forge-github`: the GitHub reader (M160): GitHub's REST API onto
  the forge model (PRs, issues, checks, reviews, events, which Forgejo and
  GitLab map onto too), with its tokens from a `TokenSource`. The daemon's
  forge blocks read through it with the person's `gh` token; the platform
  will with an installation or one-use user token. It knows no blocks.
- `crates/prices`: Anthropic's list prices for Claude tokens, one table:
  the platform's broker settles hosted calls at it, and the daemon estimates
  what a Claude Code session cost with it (#398).
- `crates/testkit`: the harness for the daemon's integration tests.
- `native/ios`: the iPhone app (SwiftUI on `native/core`, aru-132). `just
  native-phone DEVICE` signs and installs it from a Mac (its simulator
  test against a control runs in the cloud's repository).
- `native/core`: what native clients share (signing, channels, panes, the
  terminal; aru-132). Its own workspace, outside `crates/` so it isn't a hub
  input. `just native-check`, and `just native-ios` on a Mac.
- `native/android`: the Android app (`app`, Jetpack Compose) and the core's
  Kotlin side it runs on (`core`, over JNI in `native/core/src/kotlin.rs`), a
  Gradle project. `native/android/setup.sh` installs the toolchain into your
  home, and `just native-android` builds both and runs the core's emulator
  tests; `native/android/test-app.sh` runs the app's UI test against a
  control (testnet's `native-android` claim).
- `crates/desktop`: the desktop app (Tauri). Outside the Cargo workspace, with
  its own `Cargo.lock`, so it releases on its own (#388).
- `web/`: the web client (TypeScript, Preact, xterm.js). The daemon embeds its
  build.
- `vendor/libghostty-vt-sys`: libghostty's sys crate, vendored so the build can
  apply `patches/` to Ghostty.

## The daemon, by layer

Paths are under `crates/daemon/src/`, except those marked `mux:`, which are in
`crates/mux/src/` (`arugula-mux`). The rule: the mux names no integration, so
nothing marked `mux:` names the edge or the block kinds.

- **Edge:** the embedded web client and `/ws` (`server.rs`), the HTTP API
  (`api.rs`), MCP (`mcp/`, what everything shares, and `arugulad-mcp`, the
  server, the table and the tools' calls, reached through `mcp/`'s `Mcp`; its tools for what lives in control, such as
  Cloud workspaces, conversations, native issues, runs and deploys, are
  in `arugulad-control-tools`, registered through `mcp/registry.rs`), share links (`share.rs`), file uploads (`upload.rs`), the WebSocket
  transport under control's relay and the peer channels (`relay_ws.rs`),
  end-to-end channels from client devices (`e2e.rs`), enrolment in control
  (`control.rs`), Windows' named pipe (`pipe.rs`).
- **Who may:** who may talk to the daemon (`access.rs`, `localauth.rs`),
  principals and grants (`mux:acl.rs`), the API for someone who isn't the owner
  (`authz.rs`), standing permission rules (`rules.rs`), file modes (`mux:perm.rs`).
- **Operations:** `ops/`: each operation (a route, its access, its MCP tool
  or kind) handled once (`mod.rs` holds the list and `HAND_WRITTEN`), with
  `mcp/ops.rs`; declared in `crates/proto/src/op.rs`
  ([docs/operations.md](docs/operations.md)). A feature crate handles its
  own as `Handle<Mine>`, routed with `op_of`, and adds MCP tools and kinds
  through `mcp/registry.rs`.
- **The mux:** `mux/` (`mux:`, with `block.rs`, `history.rs`
  and `agentenv.rs`): the task that owns the layout, the
  panes and every client (`mod.rs`), with one file per area: `attention.rs`,
  `clients.rs`, `blocks.rs`, `api_calls.rs`, `who_may.rs`, `readers.rs`,
  `machines.rs`, `info.rs`, `config.rs`, and the traits it calls out
  through, `outside.rs`. Chat is control's (M125), and the mux names none
  of it (#675): it lists who may read each pane and session (`readers.rs`),
  which the daemon's `chat_readers.rs` tells control as thread readers, and
  queues a follow-up for a pane with an opaque `Tag` it never reads
  (`followups.rs`), reporting its turn through `Followups`; rooms, threads
  and mention routing are the daemon's (`agent_mentions.rs`). In the
  daemon too: gates waiting for a person (`gate.rs`), hands (`hand.rs`),
  Web Push (`push.rs`).
- **Panes** (`mux:`): a process on a PTY and its VT thread (`pane.rs`),
  Windows' pseudoconsole (`conpty.rs`), what survives a restart (`store.rs`),
  keeping terminals open across restarts (`holder.rs`, `shim.rs`, `sys.rs`),
  prompts and commands in the output (`osc.rs`), what programs say they're
  doing (OSC 7501, `status.rs`), shell integration
  (`shellint.rs`, `shellenv.rs`), what a pane is busy with (`classify.rs`),
  process info (`procinfo.rs`), history (`history.rs`), resuming an agent's
  conversation (`resume.rs`), named keys (`keys.rs`).
- **Blocks:** what every block provides and the registry of kinds (`mux:block.rs`), agents (the block in `arugulad-agent`, registered through `features.rs` and `agent/`'s `Agents`; what the rest shares with it in `agent/`),
  browsers (`browser.rs`) and block sites (`sites.rs`, `tls.rs`, `ports.rs`,
  and `block_channel.rs` for control's block origins),
  editors (`editor/`, in `arugulad-editor`), review (`review/`, its blocks in `arugulad-review`), files (`fs.rs`, with its types in `mux:fs.rs`), forges (`forge/`, in `arugulad-forge`),
  workspaces (`labs/workspace/`), studio apps
  (`labs/apps/`),
  conversations (`conversations/`, in `arugulad-agent`), the IDE bridge (`ide/` in `arugulad-editor`, the mux's half in `mux:ide/`), invites
  (`invite/`, in `arugulad-invite`), board pins (`board_block.rs`),
  configured agent harnesses
  (`mux:inventory.rs`). Adding a block type: [docs/block-types.md](docs/block-types.md).
- **Reach:** other daemons (`hosts.rs`), machines that aren't this host
  (`mux:labs/machine.rs`), sandbox providers (the trait in `mux:provider/`,
  the `sandbox-providers` flag's gate on the one in use, `provider_gate.rs`; the
  loam adapter, `labs/loam.rs`, and `labs/sandboxes.rs` in Labs), tailscaled
  (`tailscale.rs`), outgoing TLS roots (`roots.rs`).
- **Lifecycle:** the command line (`args.rs`), startup (`lib.rs`), a
  hosted workspace's box (`arugulad-hosted`: `--hosted`, its own keys per
  box, enrolling, redialling on resume, busy and idle for control; it
  registers `hosted/`'s `Hosted`, and `hosted/` keeps its runs, archive and
  enrollment check), `install`
  (`install.rs`), Getting started (`setup.rs`), updates (`update.rs`,
  `selfupdate.rs`), `_host` (`mux:host.rs`), malloc settings (`mux:heap.rs`), paths
  through links (`mux:paths.rs`), opt-in telemetry (`telemetry.rs`, the
  answer in `arugula_proto::telemetry`, crash files from its `crash` panic
  hook, [docs/telemetry.md](docs/telemetry.md)).

## Invariants

- The mux task decides the order of every change. Other tasks send it a
  `Cmd` and wait for the answer (`crates/mux/src/mux/mod.rs`).
- libghostty's terminal is `!Send`: each pane's VT thread owns it, and
  everything else asks that thread (`crates/mux/src/pane.rs`, `crates/vt`).
- The web client's wire types are generated: after changing a type it uses,
  run `just proto-ts`. CI fails if `web/src/shared/proto.gen.ts` is stale.
- The contract's JSON Schema is generated too: after changing a type in
  `crates/control-wire`, run `just contract-schema`. CI fails if
  `contract/schema/` is stale (`contract/README.md`).
- Contract changes are additive: a field, route or value is removed, or a
  field made required, only once no daemon of the last 30 days and no
  native build in support reads or sends it. `just contract-compat` checks
  (`contract/README.md`, "Compatibility").
- Every request passes the access checks before it reaches the mux
  (`access.rs`, `authz.rs`, `arugula_core::access`).
- The daemon serves the web client itself, embedded in the binary
  (`server.rs`). That is on purpose (#387).
- `web/src` is four folders (M147): `shell/` (keys, the daemon client,
  control's trust UI, the fleet, terminals, blocks, the swarm), `platform/`
  (chat and Cloud workspace views, projects, account settings),
  `shared/` (tokens, common controls, wire types, views both draw) and
  `app/` (the one app on `app.arugula.io`, #989, which puts the platform's
  pages and the shell's views together). `platform/` imports only
  `platform/` and `shared/`, `shared/` only itself, only `app/` imports
  `app/`, and platform views reach the page through `PlatformApi`
  (`shared/platform-api.tsx`). The app's bundle holds no `shell/trust/`,
  and the daemon's holds no `platform/` or `app/`. `just web` refuses
  anything else (`web/scripts/check-imports.mjs`, M148).

## Clients

The web client and the desktop app are the clients that draw panes; the CLI
scripts them and `arugula attach` shows one in a terminal. The TUI and the
tmux -CC front end were removed (DECISIONS.md "The TUI and tmux -CC are
removed").

## Labs

A flag per feature turns on what a stranger doesn't get (#385, #464, #665):
`sandbox-providers`, `studio`, `chant-workspaces`,
`agent-delegation` (DECISIONS.md "Four Labs flags stay, renamed; the rest
graduate or retire"), and `call-transcriber` (Arugula #1922). Their old names, `vms`, `workspaces` and
`agents`, are aliases forever (`flags::ALIASES`, mirrored for control as
`wire::FLAG_ALIASES`, which also keeps `forges` for daemons from before
GitLab and Forgejo left Labs): every name that comes in goes through
`flags::canonical`/`lookup`, and only new names are listed. A feature that
leaves takes its row out of `FLAGS` and puts its name in `flags::RETIRED`,
so an old file naming it is ignored: `fountain` (daemon-side Managoat,
removed: DECISIONS.md "Daemon-side Managoat is removed"), `huddles`
(DECISIONS.md "Huddles are removed"), and, graduated or retired in the same
rethink, `chat` (control's, on unless a person turns theirs off; the import of a machine's old threads went with it), `docs`, `guest-ssh` (now a machine sharing setting, Guest SSH access, in `sharing.json`: `arugula_proto::sharing`, off by default, the owner's alone; the old flag's word is kept once), `swarm-themes`
(the swarm's views, under Theme), and `boards` (native #191: a project's boards
and epics are on for everyone; agents' `boards.read`/`boards.write` grants still gate them), and `additional-forges` and `forges` (native #523: GitLab and Forgejo blocks are on for everyone at launch); `studio` stays until the platform covers
its connector. They're named
flags in `flags.json` in the state
dir (`arugula_proto::flags`: the `FLAGS` registry, `get`, `on`, `set`, `all`;
read on every call, never cached), set by `arugulad flags chant-workspaces on` or the
owner's *Developer settings…* in the web client (`flags.list` and `flag.set`
operations). Control can push flags too, per account and per team
(`flags.control.json` beside it); the machine's own `flags.json` wins, then
the account's, then the team's (DECISIONS.md). A new Labs feature adds a row to `FLAGS` and gates itself on
it, refusing as well as hiding (#347): `Op::FLAG` on its operations (refused
by `ops::flagged`), `labs::Flagged` on its block types, and
`labs::flag(dir, flags::NAME)` anywhere else, which gives the refusal that
says how to turn it on. `labs` in the file, or the old empty `labs`
file (which a daemon moves into it at startup), means every flag the file
doesn't name. `ARUGULA_STATE_DIR` moves the state dir. A `labs` cargo feature (on by default) compiles Labs
code in or out: it lives in the crate `arugulad-labs` (`crates/arugulad-labs`), and core reaches it
only through its surface, the trait `lab_hooks::Hooks`, whose defaults are what a build without Labs does; the crate's `lib.rs` implements it and explains the pattern. Studio apps, chant workspaces, and VMs (the loam adapter, machines and the
sandboxes list) and guest ssh
(`guest_ssh.rs`; `russh` is Labs' dependency, and a build without
Labs answers `/api/guests` with 501), and the Forgejo and GitLab forges
(`forgejo.rs`, `gitlab.rs`, `tea.rs`, `forge_live.rs`,
and `forges.rs`, the connecting a block asks of Labs through the
forge's trait `OtherForges` (`arugulad-forge`'s `others.rs`); GitHub's PR and issue blocks are core, and `lab_flags::forge_allowed`
refuses the others unless Labs is on, in a block's creation, `open_config`
and each read, so a saved one comes back unavailable; with Labs off a bare
`OWNER/REPO#N` is GitHub's) are there (#452 to #457). The `Provider` trait stays
in core (`provider/`); a build without Labs never has a provider, and a saved
VM pane comes back exited, with the reason. `just check-core`
runs clippy and the tests of `arugulad` and `arugula` with the feature off.
The GitHub forge (crate `arugulad-forge`, surface `forges.rs`) and the
editor server with Claude Code's IDE (crate `arugulad-editor`, surface
`editors.rs`) are features of their own, `forge` and `editor`, on by default
the way `labs` is. Both are crates the binary registers (#232): the surface asks the registered
`Forges` or `Editors`, and with none it does what a build without them did
(nothing, or "isn't in this build"), so no call site needs a `cfg`.
`labs` turns `forge` on (Forgejo and GitLab are forges); `just check-features`
lints the daemon with neither, and with each alone.

## Building UI

Read [docs/design/language.md](docs/design/language.md) before you build or
restyle a page, pane, dialog, list or menu in `web/`: it names the kit's part
(`web/src/shared/kit/`, drawn on `/design`) for each piece and what not to
invent. The design lift moves screens onto the kit one lift at a time; a
screen that hasn't moved keeps today's pieces
([docs/design/today.md](docs/design/today.md)) until its lift merges.

| Screen | Look | Since |
|---|---|---|
| `/design` | the kit | Lift 2 (#1478) |
| a board's page, its tiles and an issue on a board (its card); Add row | the kit | Lift 5a (#1481) |
| the Overview, with its agent panel | the kit | Lift 4 (#1480) |
| Settings (You, Project, Team, a machine's, and a daemon's own `#settings`); Machines' Add a machine; Getting started (one Sheet, Add a machine) | the kit | Lift 7 (#1487) |
| Docs: the list and a Doc's page (its contents, comments and author) | the kit | Lift 6b (#1484) |
| the Inbox | the kit | Lift 6d (#1486) |
| Chat: its rooms, a room's messages, a thread and Details | the kit | Lift 6c (#1485) |
| everything else | today's pieces | |

The design lift (Arugula #1477 onward) moves screens to the v6 kit one phase
at a time. Until a screen's row says otherwise, work on it keeps today's look.
Every new colour, face, size or shape names a role token in
`web/src/shared/kit/tokens.css`, never a legacy alias (`--bg`, `--fg` …).

| Screen | Look | Since |
|---|---|---|
| Every screen | today's, painted by the role tokens and Look's sliders | Lift 1 (#1477) |

## Commands

- `just bootstrap`, then `just web`: toolchains, web dependencies, and the web
  build the daemon embeds.
- `just check`: what CI runs: `just test` (nextest, doctests, the web
  typecheck), then the web import rule and its tests (`just web-imports`),
  the `proto-ts` check, fmt and clippy, for both workspaces (the root's
  and the server's).
- `just e2e`: the browser specs. `just e2e-webkit`: WebKit's. CI runs
  WebKit's specs, `just check-core`, the platform on Postgres and the
  test stack's claims and specs nightly and on a release candidate
  (`.github/workflows/rare-nightly.yml`), not on each push to main; a
  daemon release needs them to have passed (docs/development.md,
  "Releasing").
  `just e2e-spec e2e/<name>.spec.ts`: only the ones named.
- In a session on a hosted dev box (your branch is `arugula/...`): run the
  specs you wrote or changed with `just e2e-spec`, one at a time
  (docs/testing.md, "On a dev box"), and don't commit
  `web/src/shared/proto.gen.ts` or blessed fixtures (`ARUGULA_BLESS=1`'s
  `tests/fixtures/`): regenerate them to build and test, leave them out of
  your commits, and say so; the lead regenerates them on the rollup. A
  board's issue agent (its prompt says so) has no rollup: its branch is its
  pull request, so regenerate and commit them, as on any other machine.
- `just dev`: a dev daemon on 7682 (state in `~/.local/state/arugula-dev`)
  and Vite on 5173, leaving your daily daemon alone.
- `just proto-ts`: regenerate `web/src/shared/proto.gen.ts`.
- Some suites run only on main, not on a pull request. Run them yourself
  before a pull request that touches what they cover is ready:
  - web paths, page titles and `#` fragments: `cd web && npm run paths`;
  - in the cloud repo (arugula-salad/cloud), a control route:
    `cargo test -p arugula-control-base --lib -- routes::` (a `routes.toml`
    edit also regenerates this repo's `contract/api/routes.json`); control's
    tables: `cargo test -p arugula-control-base --lib db::tables`, then
    `just control-tables`;
  - CLI help (no `#N` in clap doc comments):
    `cargo test -p arugulad-base --lib help`;
  - MCP tool text: `cargo test -p arugulad --bin arugulad whole_tests`
    (`ARUGULA_BLESS=1` re-blesses `mcp-tool-list.json`); MCP instructions:
    `cargo test -p arugulad-mcp`;
  - e2e: a pull request runs shards 1–2 and the merge queue all 12, so grep
    all of `web/e2e` for any rail item, label or key you change.
- In a worktree, set `CARGO_TARGET_DIR` to a directory of its own, so
  parallel builds don't share one `target/`, and put it under `~/.cache`
  (`~/.cache/arugula-<worktree>-target`, `<worktree>` the worktree's folder
  name), not in or beside the worktree: a machine can keep its caches on a
  disk of their own. If `CARGO_TARGET_DIR` is set already (a hosted session
  sets it), keep it. Closing the worktree removes its dir, a hosted
  session's end removes its user's, and the daemon sweeps the rest: a dir
  that no live worktree owns, untouched for 3 days and with no build
  running in it. A new one builds cold;
  `just build-cache` sets up caches its worktrees share (Ghostty's Zig
  build, sccache), per machine (docs/development.md, "Caches for
  worktrees").
- Dev builds carry line tables only, and dependencies no debug info
  (Cargo.toml says how to get full info for a debugger). Changing that
  rebuilds the whole target dir, both ways.
- One suite runs at a time per machine: `just test`, `just check` and
  `just e2e` build, then wait for `scripts/suite-lock` while another worktree's
  tests run. Two at once wedge macOS's syspolicyd, and the tests fail by the
  hundred. Waiting can take a while, so run them in the background (or an
  Arugula pane). Agents building side by side: `CARGO_BUILD_JOBS=4`.
  Run suites through `just`: a `cargo nextest run` of your own skips the
  lock.

## Release notes

A pull request that changes what people using Arugula get adds a file in
`docs/notes/` (`docs/notes/README.md` has the format): its `line` says, in one
sentence, what it means for them. A change nobody would notice says so in a commit
message instead: `Release-note: none, WHY`. The `notes` check fails until it has one
or the other; a change only to docs, tests, CI or scripts needs neither. Releases
are built from these, so nobody writes a release's notes at the end.

## Changing CI, and a red main

- main takes pull requests through GitHub's merge queue: `gh pr merge N`
  queues one, and it lands once its group passes the whole suite, about
  20 minutes later. If its group fails, the pull request leaves the queue;
  read the failing job's log, fix what it shows, and only then queue it
  again. Re-queue it unchanged only for a flaky test you can name, and say
  which in the pull request: the same failure queued again fails every pull
  request behind it. A CI change is tested
  the same way, so it needs no branch run first (docs/development.md,
  "Merging through the queue"). The `full-check` label runs check.yml on the
  branch for an earlier answer.
- When main goes red and the same job fails again on its retry, revert
  the commit that broke it within about 30 minutes and bring the change
  back with its fix in a new pull request. Don't fix forward while others
  land on top (docs/development.md, "When main goes red").

## What Arugula builds, and what it waits on chant for

Arugula is built on chant, as terragucci and sql-yodeler are. A feature
goes in chant core when other products on chant would share it, else in a
chant lexicon when it belongs to one target, else in Arugula. Arugula
keeps people and machines: identity, where things run, triggers and
schedules, the inbox and push, secret values, and its own words and UI.
Releases, approval rules, environments and promotion, plans and stale
checks, and CI verdicts are chant's.

A pull request that builds something this rule puts in chant, instead of
waiting for chant, adds a row to #1988 (epic: Arugula on chant) with the
chant issue it waits on, filed if there's none, and a reason from
Arugula's users; convenience isn't one. When chant ships it, the row's
child issue drops Arugula's copy.

## Binaries

No screenshots, recordings, builds or archives in the repo, on any branch:
every clone downloads them for good. A PR's pictures go in its description
(drag them in on GitHub), not in a commit or a `pr-assets/` branch, which a
ruleset now refuses. The only binaries are the app icons (desktop, iPhone,
the web app's install icons) and the web favicon; `scripts/check-binaries`
fails on any other, and on any file
over 1 MiB. It runs on every PR (`.github/workflows/binaries.yml`) and in
`just check`.

## Milestone codes

Comments carry codes like M43 and S21. They name milestones and spikes from
the original plan; the index at the top of
[docs/plan-archive.md](docs/plan-archive.md) says what each was. When you
touch a module anyway, replace its leading "M43:" tag with a plain name.

## Decisions

The decisions that still constrain the code are chant decision records, one
file each in [docs/decisions/](docs/decisions/) (`aru-001` …), indexed by
section in [DECISIONS.md](DECISIONS.md). A reference to `DECISIONS.md "Some
title"` names the record with that title. Before you change one of these,
read its record; if you change it, change the record in the same PR (its
body, and `constrains` when the code it names moves), and run `just
decisions` to rewrite the index, which `just check` checks. A new decision
is a new record with the next id. `chant workspace records --current` lists
them, and `chant workspace check` validates them against the kind.
