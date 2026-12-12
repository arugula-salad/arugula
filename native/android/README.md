# Android

The Android app, and the Rust core in `../core` (signing in, the channel to a
machine, the terminal) for Kotlin, which it runs on.

- `app/`: the app (#1249), Jetpack Compose on Material 3 in Arugula's look. It
  does what the iPhone app does: signs in through a Custom Tab and the
  `arugula://signin` callback, keeping the session encrypted under a Keystore
  key in `noBackupFilesDir`; a phone's bar that's always there, Home ·
  Boards · ＋ · Chat · More, with Docs, Machines, Running and Settings in
  More (a slim rail on its side; `Places.kt`, Arugula #1814), and on a
  tablet the web's five places, Overview · Boards · Docs · Machines · Chat,
  in a navigation rail (#1362), each headed by the project's menu, New, the bell (the
  Inbox) and your picture (your name, Settings in a web view, Send feedback,
  the version and Sign out: `Account.kt`); the Overview's chief of staff (in a
  team's project: the staff room, who leads it, a peek at its session), Needs
  you (answered in the row), New ideas, boards with their leads (a lead's name opens that agent; Board thread is its own button), and people;
  the zoom from a board's row to its Board level (its lead card and tickets by group, `BoardLevel.kt`) and a ticket's Work level,
  each at an `arugula://p/…` address a link opens (`Zoom.kt`), the Work level
  with its sessions live: terminals typeable at the pane's own size, agent
  blocks, hosted sessions and their asks over them (`WorkLevel.kt`, #1637); Docs, a word that #1364 lists
  them; a board's thread and lanes; chat rooms on the
  live stream, where an ask's link unfurls into the ask, answered there
  through its board (`AskCard.kt`, #1633); Machines as one page of machine › session › pane rows (beside
  the session's live tab on a tablet), a session a tab at a time, and a
  pane's terminal. Its fonts are fetched
  into the build at a pinned commit and checked, as the iPhone's are. A debug
  build reads `-Parugula.control=URL` for another control.
- `core/`: an Android library. Its Kotlin (`io.arugula.core`) calls the core
  over JNI (`../core/src/kotlin.rs`), which goes through the same `aru_*`
  functions the iPhone app's Swift calls, so both apps behave the same. Its
  Gradle build runs `cargo ndk` for each ABI in `arugula.abis`
  (`gradle.properties`): `arm64-v8a` for phones, `x86_64` for the emulator.
- `setup.sh`: the toolchain, into your home: the SDK's command-line tools,
  platform 36, build tools, NDK r29, the emulator and an image, the AVD
  `arugula-core`, Gradle 9.9.2 (which `gradlew` runs: the repository keeps no
  binaries, so no wrapper jar), Rust's two Android targets and cargo-ndk 4.1.2. Run it again
  to check. `setup.sh emulator` installs only what an emulator needs.
- `test-emulator.sh`: the instrumented tests (`core/src/androidTest`) on a
  device: the one adb already has (`ANDROID_SERIAL`), else the AVD, booted
  headless and shut after.

## What Kotlin can do

| | |
|---|---|
| Sign in | `SignIn.start(url, name)`; open `link` in a Custom Tab; when the page sends the browser to `arugula://signin?ticket=…&grant=…`, `finish(thatAddress)` gives the session's JSON, to keep (encrypted with a Keystore key). |
| Session calls | `Control(session).get("/api/projects")`, `post(...)`, `call(method, path, body)`: control's JSON. A refusal throws `CoreError` (`status`, `reason`; `signedOut` means sign in again). `ChatLive(control) { … }` is chat's live stream. |
| A machine | `Link(control, machineId) { … }`: `feed(panes, terms)` takes what's queued into each pane's `Term`, `panes` is the machine's panes, tabs and sessions as JSON, `attach`/`watch`/`view` choose what streams, `request` calls the machine's own API. |
| Input | `link.input(pane, bytes)`; `term.key(Key.ENTER, mods, text)` gives a key's bytes under the terminal's modes. |
| The terminal | `term.render()`: the rows that changed, as runs of cells with colors and flags, and the cursor. |

The `Notify` callbacks come on the core's own threads: hop to the main thread
before touching the UI. Calls that reach the network block. Call
`Core.init(context)` once first: TLS checks control's certificate against
Android's trust store through it (rustls-platform-verifier). Device keys play
no part: a machine is reached with a machine token from control.

## Running it

```sh
native/android/setup.sh             # once per machine, and after a pin changes
export ANDROID_HOME=~/Android/Sdk
just native-android                 # both ABIs and the app, then the emulator tests
```

The app's debug APK, for a phone (arm64) and the emulator:

```sh
native/android/gradlew :app:assembleDebug   # app/build/outputs/apk/debug/app-debug.apk
adb install -r native/android/app/build/outputs/apk/debug/app-debug.apk
```

On Linux the emulator needs `/dev/kvm`, so the user has to be in the `kvm`
group (`sudo usermod -aG kvm $USER`, then log in again).

The emulator tests with no Arugula are the terminal's and TLS's (against
control.arugula.io; `ARUGULA_NO_TLS_CHECK=1` skips it). `native-android.yml` runs
them nightly on a GitHub runner. The whole flow (sign in a fresh account
through the native callback, list projects, post in chat, and type into a
relayed pane) runs against the cloud repository's test stack:

```sh
native/android/test-emulator.sh http://127.0.0.1:PORT box-systemd ROOM /tmp/handoff
```

It writes the sign-in's ticket to `HANDOFF/ticket` and waits for the address
the Allow was sent to in `HANDOFF/callback`, as the iPhone's `test-sim.sh` does.

The app's own UI test (`app/src/androidTest`) taps the same flow through the
app, as the iPhone's `FlowTests.swift` does: sign in, a phone's bar, More and
＋ New (Back closing each), or a tablet's five places, the heading's bell and picture, the board's question answered on the
Overview, a stand-in agent's to-do marked Done there with a note, a message in chat, a command in a new terminal, Docs, and sign out
from your picture. Testnet's `native-android` claim runs it, with the same arguments:

```sh
ARUGULA_BOARD=TITLE ARUGULA_ASK=QUESTION \
  native/android/test-app.sh http://127.0.0.1:PORT box-systemd ROOM /tmp/handoff
```

Its screenshots land in the handoff directory.

## Acknowledgements

Your picture's menu opens Acknowledgements (`Notices.kt`): every crate,
library and font the app carries, with its licence (Arugula #2193). It reads
`app/src/main/assets/notices/notices-*.txt`, which `just native-notices`
writes: `core` (cargo-about over `native/core` for the two ABIs, with
`jni`), `gradle` (the release build's runtime dependencies, by the
AboutLibraries plugin's `:app:exportLibraryDefinitions`; `app/notices/`
fills in what a POM leaves out) and `fonts`. Play services' and Firebase's
POMs name only Google's Android SDK terms, so they're listed with that name and
link, and each AAR's `third_party_licenses` (what Google's oss-licenses plugin
reads) adds the open-source code it builds in, with each one's text (#2196).
`just notices-check` fails when one is older than what it's made from.

## Firebase

Until there's a Play developer account (it needs a D-U-N-S number, so the
business incorporated first), test builds go out through Firebase App
Distribution, in the Firebase project `arugula-dev` (push stays on
`arugula-2bd0f`, #1436). `just native-android-release --firebase` builds a release APK
(`:app:assembleRelease`; App Distribution installs APKs, not AABs), checks with
`apksigner` that it's signed with the upload key and nothing else, and sends it
to the tester group `testers` through the App Distribution API
(`scripts/native-android-firebase.py`: the upload, its operation, the release
notes, the distribution). Its notes are the commits since the last release tag.

- **The same upload key** as [Play](#play) signs it, so a later move to Play
  can keep the app's signature, and a tester's install update from Play in
  place (see the end of this section).
- **The secrets:** the four upload key ones in the Play table below, and
  `ANDROID_FIREBASE_SERVICE_ACCOUNT_JSON` (the App Distribution service
  account's JSON key), from the environment or Infisical, where
  [Play](#play) says.
- **The app** is `ANDROID_FIREBASE_APP` (default `arugula-dev`'s
  `io.arugula.app`, `1:243774790365:android:bede3fcbb604c4b98c5934`, so it
  needn't be set), and the groups `ANDROID_FIREBASE_GROUPS` (aliases,
  comma-separated, default `testers`).
- **versionCode** is the commit count, as for Play.
- **`--dry-run`** signs with a throwaway key, prints the release notes and
  doesn't upload; it needs no secrets. **`--no-upload`** signs with the upload
  key and prints the APK's path.

### What Aaron does in Firebase

1. **Start App Distribution:** Firebase console (`arugula-dev`) > Release &
   Monitor > App Distribution > Get started, for the Android app
   `io.arugula.app`.
2. **Testers:** App Distribution > Testers & Groups > Add group, named
   `testers` (its alias must be `testers`), and add the testers' emails.
3. **The service account:** Google Cloud console (`arugula-dev`) > IAM &
   Admin > Service accounts > Create: give it the role **Firebase App
   Distribution Admin**, then Keys > Add key > JSON. Save the key in Infisical
   (project Arugula, env `prod`, `/android-release`) as
   `ANDROID_FIREBASE_SERVICE_ACCOUNT_JSON`, and delete the downloaded file.
4. **The upload key**, if `/android-release` doesn't have it yet: run
   `scripts/native-android-upload-key` once. It prints the key's SHA-1 and
   SHA-256.

App Distribution needs no SHA fingerprints in `arugula-dev`. Push's stay in
`arugula-2bd0f`.

From then on, `just native-android-release --firebase` is the whole release.

**A tester installs it** from the email invite: accept it on the phone (with
a Google account), which installs the Firebase App Tester app, or opens it.
App Tester lists the build: Download, then let App Tester install apps
("Install unknown apps" in Android's settings, which it asks for), and
install. Later builds show up in App Tester, with a notification.

The Play lane below stays for when the account exists. Its first upload to
Play must be signed with this same upload key (`--no-upload`, as it says).
Once testers have Firebase builds, Play App Signing must keep this key as the
app signing key: choose to use your own key (export it with Play's PEPK tool
from the keystore in Infisical) rather than "Google-generated key", which
would sign Play's builds with a new key that can't update the Firebase
installs (testers would uninstall first). Then make a new upload key for Play
(App integrity > Request upload key reset).

## Play

`just native-android-release` ships this checkout to Play's internal testing
track (#1250), as `just native-testflight` ships the iPhone app. It builds a
release AAB (`:app:bundleRelease`), checks that it is signed with the upload
key and nothing else, and uploads it through the Play Developer API
(`scripts/native-android-play.py`: an edit, the bundle, the track, the commit).
It needs the JDK on PATH (`mise exec java@temurin-21 -- just …`) and
`ANDROID_HOME`, as `just native-android` does, and PyJWT, as the TestFlight
script does.

- **The secrets:** in Infisical (project Arugula,
  `ccb05bfb-23a7-48ae-bcab-b1e31e438aa2`, env `prod`, path `/android-release`),
  or the environment under the same names, which win:

  | Name | What |
  |---|---|
  | `ANDROID_UPLOAD_KEYSTORE_B64` | The upload keystore (PKCS12), base64 |
  | `ANDROID_UPLOAD_STORE_PASSWORD` | Its password |
  | `ANDROID_UPLOAD_KEY_PASSWORD` | The key's password (the same, in PKCS12) |
  | `ANDROID_UPLOAD_KEY_ALIAS` | The key's alias (`upload`) |
  | `ANDROID_PLAY_SERVICE_ACCOUNT_JSON` | The Play service account's JSON key |

  The keystore goes to a file only you can read while the build runs. No
  secret goes on a command line or into a log. Without one it stops, naming
  what's missing, and where it looked. `ANDROID_INFISICAL_PROJECT`,
  `ANDROID_INFISICAL_ENV` and `ANDROID_SECRETS_PATH` read another Infisical
  project, env or path; `scripts/native-android-upload-key` reads them too.
- **The upload key:** `scripts/native-android-upload-key` makes it once
  (keytool, RSA 4096) and puts the first four in Infisical. It prints only the
  certificate's fingerprints. It refuses when Infisical already has a
  keystore: Play knows the upload key, and replacing a lost one is a request
  in the Play Console (App integrity > Request upload key reset).
- **versionCode** is HEAD's commit count, so each commit on main uploads above
  the last (`ARUGULA_VERSION_CODE=N` overrides it). Play refuses a versionCode
  it has had, so the same commit doesn't upload twice. The version name is
  `versionName` in `app/build.gradle.kts`.
- **`--dry-run`** signs with a throwaway key made for the run and doesn't
  upload: it needs no secrets. **`--no-upload`** signs with the upload key
  and prints the AAB's path, for an upload by hand.
- The build has the core's ABIs only (`arugula.abis`: arm64-v8a and x86_64),
  so Play doesn't offer it to 32-bit phones.

No CI job runs this yet.

### What Aaron does in the Play Console

1. **The app:** Play Console > Create app: "Arugula", app, free. Its package
   is set by its first upload: `io.arugula.app`.
2. **The upload key:** with Infisical access, run
   `scripts/native-android-upload-key` once (it fills `/android-release`).
3. **Testers:** Test and release > Testing > Internal testing > Testers:
   create an email list (Jake and the tester), save, and copy the opt-in link
   for them.
4. **The first upload, by hand** (Play takes an app's first AAB only in its
   Console): `just native-android-release --no-upload`, then Internal testing
   > Create new release, and upload the AAB at the path it prints. Play asks
   about **Play App Signing**: keep "Google-generated key", unless testers
   already have [Firebase](#firebase) builds, which need this key kept as the
   app signing key (see there). The upload key is then the one that signed
   this AAB. Roll the release out.
5. **App content**, which Play asks for before that rollout (Policy > App
   content): the privacy policy (`https://arugula.io/privacy`), ads (none),
   app access (sign-in required: testers sign in with their own account),
   content rating, target audience (18+) and data safety (what the app sends:
   `docs/what-leaves-your-machine.md`). Internal testing needs no store
   listing.
6. **The API's service account:** in Google Cloud (project `arugula-2bd0f` will
   do), enable the Google Play Android Developer API, create a service account
   and a JSON key for it, and save the key in Infisical `/android-release`
   as `ANDROID_PLAY_SERVICE_ACCOUNT_JSON`. Then Play Console > Users and
   permissions > Invite new users: its email, with access to Arugula and
   "Release apps to testing tracks". From then on, `just
   native-android-release` is the whole release.
7. **Firebase:** Test and release > App integrity > App signing: copy the
   **app signing key's** SHA-1 and SHA-256 (and the upload key's), and add
   them in Firebase (`arugula-2bd0f`) > Project settings > the Android app
   `io.arugula.app` > Add fingerprint (#1436).

A personal developer account (not an organization's) must run a closed test
with 12 testers for 14 days before production. Internal testing doesn't need
it.
