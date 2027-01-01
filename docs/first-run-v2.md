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
- **Chief of staff:** when `start_agent` starts one that takes over from
  none, `opens_first_run` (`crates/arugulad-mcp/src/tools.rs`) adds its first
  conversation (`crates/arugulad-control-tools/src/recipes/cos-first-run.md`)
  after its recipe. The conversation is the hello and "What are you working
  on?", then the setup that fits. When it's done, one post in `staff` with
  `signal: "first_run_ready"` opens the full app (#2451). With the switch
  off, its first prompt is today's.
- **In a test:** fake the app as `control-dropped.spec.ts` does:
  `page.addInitScript(() => Object.assign(window, { __arugulaApp: { name: "Arugula app on test-mac", firstRunV2: true } }))`.

## The account, made in the app (#2449)

The new first run's first screen (`FirstRunV2`) has one button,
**Continue with GitHub**. Signing up and signing in are the same step there:
control makes the account on a first GitHub sign-in. Nothing goes through
the person's browser.

1. The daemon's page starts the machine's join (`setup.control`, as Getting
   started's Sign in does). It hands the join's link to the app's
   `first_run_signin` command, or hands over the control if the machine is
   in already.
2. The app checks that the daemon names that control (`GET /api/setup`)
   and asks it for a sign-in ticket, as its browser sign-in does
   (`cloud::ticket`). It then opens a private window of its own on the
   link (`crates/desktop/src/signin_window.rs`). The window keeps no
   cookies and shares none with the app's windows, and it sits over the
   window that asked. Its pages hear `__arugulaApp.signIn = { ticket }`
   (`appSignInTicket()` in `web/src/shared/desktop.ts`).
3. On control's page in that window:
   - the gate goes straight to GitHub (`trust/gate.tsx`);
   - the machine is added without a dialog (#2160's one-click path);
   - the page goes on to `#app=<ticket>` (`trust/approve.tsx`), which
     allows itself (`trust/prompts.tsx`).

   Someone who can put the machine in a team still picks in the dialog.
   A ticket on any other page still asks for Allow.
4. Allowing sends the window to the app's loopback port with the grant. The
   app catches that navigation (`caught`), so the window never loads it.
   The window closes, and the window that asked redeems the grant on
   control's page (`#app-redeem=`), as the browser's hand-over does. From
   there it goes on to the platform page.

While the window is open, and for a few seconds after, the join it made
moves no window and starts no browser sign-in (`signin_window::busy` in
`follow_join`).

What doesn't work in the window:
- GitHub's passkeys;
- "Continue with Google" or "Continue with Apple" on GitHub's sign-in page.

Google refuses sign-ins in an app's webview. GitHub has no such rule, and
its password, two-factor codes and sign-up all work there.

## The test

`web/e2e/first-run-v2.spec.ts` starts a daemon at its first start and opens
its page three ways. In the app with the switch on, the new first run shows
and nothing else does. In the app with the switch off, and in a plain
browser, the home is today's Your work. The desktop's unit test
(`reads_the_state_under_either_name`) checks the file and the init script
both ways.
