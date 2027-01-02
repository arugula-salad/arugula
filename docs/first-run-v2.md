# First run v2: the switch

The new first run is built behind a switch that's off for everyone
(Arugula #2448; Doc pdc_76b0e970557689bf9ffb842b8a093bf5, "The ideal first
run: our talk"). In the new run, the account is made in the desktop app, then
the chief of staff opens full screen and asks what you're working on. Its
pieces merge to main in small PRs (#2449 to #2453). While the switch is off,
today's run doesn't change: setup, then Your work.

## Where it lives

It's one empty file in the daemon's state dir:

| OS | File |
|---|---|
| macOS, Linux | `~/.local/state/arugula/first-run-v2` (`$XDG_STATE_HOME/arugula/first-run-v2` when that's set) |
| Windows | `%LOCALAPPDATA%\arugula\state\first-run-v2` |
| anywhere | `$ARUGULA_STATE_DIR/first-run-v2`, when `ARUGULA_STATE_DIR` moves the state dir |

If the file is there, the switch is on. What the file holds doesn't matter.
Nothing in the app offers the switch: it's for rehearsals and the CI test
(#2454).

Why it's a file and not a flag in `flags.json`:

- A flag shows in Developer settings.
- `labs` in `flags.json` turns every flag on, so every Labs machine would get
  the new run.
- Creating `flags.json` also unlocks Developer settings on the rehearsal
  machine.

It's the machine's switch, not the account's, because the first screen comes
before there is an account.

## Turning it on for a rehearsal

A rehearsal needs both halves out. The desktop app tells its pages the
switch, so it needs an app cut from this change on (`just release --app`).
The daemon's page draws the new first run, so it needs a daemon release.

On a fresh machine (a Tart VM), before opening the app for the first time:

```sh
mkdir -p ~/.local/state/arugula
touch ~/.local/state/arugula/first-run-v2
```

Then open the app. The setup page installs the daemon as usual. Next then
opens the daemon's page, and it shows the new first run instead of Your work.

The app reads the file when it opens a window. To turn the switch off,
delete the file and quit and reopen the app: the first-start home is Your
work again.

The switch only works in the desktop app. A plain browser on the same
machine always gets today's run. On a machine that already ran Arugula, the
switch only shows while the machine is at its first-start home: nothing but
the idle shell its first start made (`firstStartHome`). Once you've used that
shell, the window shows today's app, with the switch on or off.

## Reading it in code

There is one check for the new flow's pieces to gate on:

- **Rust:** `arugula_proto::first_run::v2(state_dir)` (`crates/proto/src/first_run.rs`).
  It's read on every call, as the flags are.
- **Desktop:** the app reads the file itself (`first_run_v2` in
  `crates/desktop/src/main.rs`), because its setup page runs before there's
  a daemon to ask. The `setup` command reports it as `v2`. With the switch
  on, the ready line doesn't promise Your work.

  The app's init script tells every page in its windows (the daemon's,
  control's and the platform page) `window.__arugulaApp.firstRunV2 = true`
  (`init_script` in `crates/desktop/src/cloud.rs`). The key is left out when
  the switch is off, so the script is byte-for-byte what it was.
- **Web:** `firstRunV2()` in `web/src/shared/first-run.ts`. It's true only in
  the app window of a machine whose switch is on, on any page. The daemon's
  page asks `firstRunV2Home(client, frame)` (`web/src/shell/ui/first-run.tsx`):
  the switch is on, this is the daemon's own page, and the machine is at its
  first-start home. `App` (`web/src/shell/ui/app.tsx`) then draws
  `FirstRunV2` in the whole window, with no rail and no sidebar. It's a
  placeholder for now, and the new flow's screens go in its place. The
  platform page's full-window chief of staff (#2451) gates on the same
  `firstRunV2()`.
  So does the walkthrough after it (#2453, `web/src/platform/walkthrough.tsx`):
  once the move is done (`firstrun.v2.handed`) and the full app's Overview
  is drawn, a card an area, until Skip or Done
  keeps the account pref `firstrun.v2.walked`. It's the one tour in the app,
  the one exception "Hints come from facts" (aru-127) names, and it stays
  behind the switch.
- **Chief of staff:** when `start_agent` starts one that takes over from
  none, `opens_first_run` (`crates/arugulad-mcp/src/tools.rs`) adds its first
  conversation (`crates/arugulad-control-tools/src/recipes/cos-first-run.md`)
  after its recipe. The conversation is the hello and "What are you working
  on?", then the setup that fits. When it's done, one post in `staff` with
  `signal: "first_run_ready"` opens the full app (#2451). With the switch
  off, its first prompt is today's.
- **In a test:** fake the app as `control-dropped.spec.ts` does:
  `page.addInitScript(() => Object.assign(window, { __arugulaApp: { name: "Arugula app on test-mac", firstRunV2: true } }))`.

## The chief of staff starts by itself (#2450)

With the switch on, nobody presses Start. The full-window chief of staff
(`FirstRunPlace`, #2451) draws `StaffAuto` (`web/src/app/panel-staff.tsx`)
in place of Start while no chief of staff leads the staff room. An asleep
one keeps "Run it on another machine".

1. Once the fleet has a machine that can run it (the one Start would pick),
   two things are asked at once: the machine's `GET /api/agents/adapters`
   and the reader's grants.
2. If Claude Code's readout says it isn't signed in, one plain step shows
   instead. Install it with `curl -fsSL https://claude.ai/install.sh | bash`,
   unless it's found, then run `claude` and sign in. The step has no button:
   the readout is asked again every 3 s, and it starts as soon as the
   readout says it's ready.
3. If the adapter's entry says `no_node` (no Node 20+ for the adapter its
   start installs, #2426), a step the same way says to install Node
   (`mise use -g node@22`, or nodejs.org), and starts once it's there.
4. Otherwise the grants Start's card would ask for are given as the reader,
   with no card. Then start_agent runs as Start's does, with `keep: true`.
5. A start that fails with the daemon's words for Claude Code missing or
   signed out, or for no Node (#2426, #2080), shows the same step. Only another start can
   tell then, so it tries again every 20 s. Any other failure says why,
   with Try again.

The readout is the claude entry's `claude: {found, signed_in}` (Rust:
`claude_code` in `crates/daemon/src/agent/adapters.rs`). It only reads
files and the PATH, so it's cheap to ask often.
- `found`: `claude` is found the way #2426 finds Node, because launchd's
  PATH is bare. It looks on the PATH an agent gets (the login shell's,
  #161), beside the Node mise installed (`npm -g`), in mise's shims, in
  `~/.local/bin` and `~/.claude/local` (its installer's), and in Homebrew's
  dirs.
- `signed_in`: Claude Code's config has a login (`ClaudeLogin`), or the
  environment has an API key or token.

Only `signed_in` decides, because the adapter's SDK brings its own Claude
Code. `found` only picks the words.

In the app, it starts only once the app names this machine as its own
(`ownMachine`, #2444), waiting at most 15 s. A join turns remote input off
(#2320), so a channel through control's relay holds even the owner to
watching; only the app's own channel to its daemon doesn't. A start refused
with "only the owner can do that" is tried again for 10 s as a backstop,
then says why.

One start between windows. The daemon is the backstop: start_agent's
`keep` answers with the chief of staff already running on that machine for
that project, whether its start has finished or not. It starts nothing and
closes nothing. Without `keep`, a start replaces the running one, as Start
and Restart do. On the page, while a start is on its way, this page's own
guard (`justStarted`) holds. So does a stamp in localStorage, under a Web
Lock where the webview has Web Locks, for the lead's grace (30 s). A reload
or a second app window then reads the room until its lead is named,
instead of starting another. If this page started one and nothing leads
after the grace, it says why, and only Try again starts it again.

## The account, made in the app (#2449)

The new first run's first screen (`FirstRunV2`) has one button,
**Continue with GitHub**. Signing up and signing in are the same step there:
control makes the account on a first GitHub sign-in. Nothing goes through
the person's browser.

1. The daemon's page starts the machine's join (`setup.control`, as Getting
   started's Sign in does). It hands the join's link to the app's
   `first_run_signin`, or hands over the control if the machine is in
   already.
2. The app (`crates/desktop/src/signin_window.rs`) checks that the daemon
   names that control (`GET /api/setup`). It makes a nonce it keeps, and
   asks control for a sign-in ticket (`cloud::ticket`) with
   `auto: {nonce: sha256(nonce), join: CODE}`. It opens control's page on
   `…#join=CODE.SECRET&app=TICKET.NONCE`, or `#app=TICKET.NONCE`:
   - on macOS in a sign-in sheet over the app's window
     (`ASWebAuthenticationSession`). It's Safari's session, so GitHub's
     passkeys work, and someone signed in to GitHub picks their account
     once;
   - elsewhere in a private window of the app's own, over the one that
     asked.
3. On control's page (`web/src/shell/trust/`):
   - Signed out, the gate goes straight to `/auth/github` with the ticket
     and nonce (`appSignInUrl`). The join's secret stays on the page.
   - Control checks the nonce against the ticket and shows GitHub's account
     picker. It then marks the session it makes as signed in for that
     ticket.
   - `GET /api/app-login/{id}` then answers `auto: true` and the join's
     code, and only to that session. So the machine is added with no
     dialog (when there's no team to pick), and the ticket is allowed with
     no prompt.
   - A browser signed in already goes through GitHub once for the ticket
     (`bindAppSignIn`).
   - Anything control doesn't vouch for asks as always: a control from
     before, a wrong nonce, or the same link elsewhere.
4. Allowing sends the page to the app's loopback port with the grant:
   - The app's listener takes it (`cloud::await_grant`). Its page opens
     `arugula://signed-in`, the sheet's callback, and that ends the sheet.
     The window catches the navigation instead.
   - The sign-in closes, and the window that asked says "Finishing
     sign-in…". It waits, at most 10 s, until the daemon says it has joined
     this control with its id (`joined_to` in `signin_window::finish`,
     #2450). That fills what `own_daemon` answers, so the platform page's
     first connect to its machine is the app's own channel, not control's
     relay, where the join's remote input off (#2320) holds even the owner
     to watching. After 10 s it goes on anyway.
   - The window then redeems the grant on control's page
     (`#app-redeem=`), as the browser's hand-over does.
   - From there it goes on to the platform page.

While the sign-in runs, and for a few seconds after, the join it made
moves no window and starts no browser sign-in (`signin_window::busy` in
`follow_join`).

What this doesn't stop is a program on the same computer. It can run this
same flow: ask for a ticket, keep its own nonce and open a sheet. What
stands in its way is a person's click: GitHub's account picker, and
macOS's consent over the sheet, as the Allow prompt is for a browser
(docs/control-e2e.md, "Page-only actions need a browser and a passkey").

Outside macOS, the window can't use GitHub's passkeys or "Continue with
Google" on GitHub's sign-in page. Google refuses sign-ins in an app's
webview.

## The test

`web/e2e/first-run-v2-start.spec.ts` covers the start (#2450). With the
switch on, it starts with no press and says hello. A reload and a second
window mid-start don't start another. With Claude Code missing, then
signed out, the step shows, then it starts once it's ready. The daemon's
own words show the same step. With the switch off, Start is today's.

`web/e2e/first-run-v2.spec.ts` starts a daemon at its first start and opens
its page three ways. In the app with the switch on, the new first run shows
and nothing else does. In the app with the switch off, and in a plain
browser, the home is today's Your work. The desktop's unit test
(`reads_the_state_under_either_name`) checks the file and the init script
both ways.
