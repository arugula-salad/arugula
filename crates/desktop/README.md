# Arugula desktop

The desktop app (M46, Tauri 2): the daemon's own web client in a native
window, with a tray, updates, deep links and a bundled daemon for first
install.

It's outside the Cargo workspace, with its own `Cargo.lock`, so it builds and
releases on its own (#388). It depends on `arugula-proto` by path.

Start with `src/main.rs`, then `src/service.rs` and `src/updates.rs`.
`src/daemon.rs` is the *Daemon* menu (tray, app menu, Dock) and the
notification when control drops this machine. `src/notices.rs` shows what
control would push this device (chat, the machines' panes, projects), while
the app runs, once control's page turns *Notify this device* on: a webview
has no Web Push. Only the app's own pages,
the daemon's, control's and the platform page's stay in the window; other
sites go to the browser.
`src/offline.rs` keeps a signed-in window usable while control doesn't
answer (Arugula #2433): it shows the daemon's page with a notice, and goes
back to control's page once control answers.
`src/frames.rs` is why a block's frame stays too, and `src/platform.rs`
why the platform page does (on the origin control's `/control.json` says,
with the same window permissions as control's page).
`just desktop-check` checks it.

A guided session's screen recording (Arugula #2261, `src/screen.rs`):
the daemon can't record the screen, since macOS gives Screen Recording only
to an app the person allows and arugulad has no bundle. So in the app on a
Mac, a call's page (control's, the platform page) asks the app to run
`screencapture -v` as its child, under Arugula's permission, into
Movies/Arugula, named with the moment it started. The daemon's
`guided_clips` finds it there and reads its start from that name. The
first start shows macOS's prompt (`CGRequestScreenCaptureAccess`) and is
refused until the person allows it. One recording per session: a second
window on the same call joins it. A recording stops when its session ends
(from any device), when its call is hung up, when the last page that
started or joined it goes, when the app quits, and after 3 hours. Only the
top-level page of control or the platform page, not under `/embed`, may
ask, from its own origin: a block's, an embed's or a Doc prototype's frame
is refused.

Passkeys in the window (D2, macOS): a WKWebView gets WebAuthn only for a
site the app is associated with. A release built with the Developer ID
provisioning profile (`APPLE_PROVISIONING_PROFILE`, `just desktop-macos`)
carries it as `Contents/embedded.provisionprofile` and is signed with
`webcredentials:control.arugula.io` (`scripts/macos-sign`); control names
the app back in `/.well-known/apple-app-site-association`. Only then does
control's page in the window keep its passkey button (`src/cloud.rs`,
`passkeys_on`). Without the profile the app is built as before.

## A keychain prompt after an update (#1647)

macOS may ask, once, for a keychain password because "Arugula wants to
use your confidential information stored in 'Arugula WebCrypto Master
Key'". The item isn't Arugula's: WKWebView makes it in the login keychain
(account `com.apple.WebKit.WebCrypto.master+io.arugula.desktop`) to wrap
the WebCrypto keys a page keeps in IndexedDB: control's page kept the
window's device key there until device keys went (#1007), and keeps none
now, so a window that never read the item again doesn't ask. Its access
list names the build that made it. Apps up to 0.27.0 were ad-hoc signed, so on a Mac that ran one, the
item names that build by its cdhash, and the first Developer ID build to
read it asks. Every release since 0.27.4 is signed with the same Developer
ID (team HNDPMQPF22, `scripts/macos-sign`), whose designated requirement
is the bundle id and the team, so once it's allowed, later updates don't
ask, and an item a signed build made shouldn't either. `scripts/macos-sign`
refuses to release an ad-hoc app, which would start it over.

What to tell someone who sees it:

- Type the login keychain's password (usually the Mac's login password;
  after a password change outside System Settings it can be the old one)
  and click **Always Allow**. The app may ask a second time, to add our
  team to the item's partition list; **Always Allow** again. It doesn't
  come back.
- **Deny** or **Cancel**: nothing the app uses now is behind it; the app
  may ask again at its next launch.
- Not knowing the password: quit the app, delete **Arugula WebCrypto
  Master Key** from the login keychain in Keychain Access, and open the
  app. WebKit makes a new item with no prompt if a page ever needs one.

Seen on lex00's Mac on 2026-10-27, `log show --predicate 'process ==
"securityd"'`: the item, made 2026-10-07 by app 0.26.1 (ad-hoc, cdhash
`1be1dd51…`), asked when 0.30.1 first read it, and stopped after
**Always Allow**.
