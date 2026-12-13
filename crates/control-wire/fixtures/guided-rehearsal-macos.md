### 0 · Make the VM (the night before: the image download is big)
On your Mac (the host), not dust:

```bash
brew install cirruslabs/cli/tart
# The same image the repo's own macOS harness uses (testnet/macos/vm.sh): Homebrew and git, user admin/admin
tart clone ghcr.io/cirruslabs/macos-tahoe-base:latest rehearsal   # pulls ~25-30 GB the first time
tart set rehearsal --cpu 4 --memory 8192 --disk-size 80
tart run rehearsal &        # with a window: this is the screen you record
```

**Paths: same username, no rewriting.** Claude Code names each `~/.claude/projects/<dir>` after the conversation's absolute folder, and every transcript line carries that `cwd`. Codex records it the same way. An outside user never rewrites their history, so neither do we. Instead, **make the tester with the same short name as you have on the host** (`id -un` on the host). Then `/Users/<you>/…` exists as their home, and the script makes or clones each repo folder in it. A tester named `admin` would leave every conversation pointing at a folder that isn't there.

In the VM, logged in as `admin` (password `admin`), in Terminal:

```bash
sudo sysadminctl -addUser <you> -fullName "<Your Name>" -password '<pick one>' -admin
sudo dseditgroup -o edit -a <you> -t user com.apple.access_ssh   # lets the script ssh in as them
spctl --status            # must say "assessments enabled", as on a real Mac
sudo spctl --global-enable   # only if it said disabled
```

Log out of `admin` and log in as `<you>` once, in the VM window, and click through Setup Assistant (skip the Apple Account). This makes the home folder.

### 1 · Copy history in (before the clock starts)
**Use a sample you don't mind seeing in a VM:** no client repos, nothing secret in the prompts. The jsonl files hold whole conversations, tool output included.

On the host (see *Copy-history script* for the flags):

```bash
ssh-copy-id <you>@$(tart ip rehearsal)       # once, so it stops asking for the password
./copy-history.sh --to tart:rehearsal:<you> --repos <repo1>,<repo2> --days 14 --dry-run
./copy-history.sh --to tart:rehearsal:<you> --repos <repo1>,<repo2> --days 14 --clone-repos
```

`--clone-repos` clones each folder's `origin` over HTTPS. A private repo needs `gh auth login` in the VM first. If you don't do that, the script makes an empty folder, which is enough for Continue here.

### 2 · Be the stranger: their tools, not ours (before the clock starts)
A real user already has Claude Code (and maybe Codex) installed and signed in. Do that now in the VM, as `<you>`:

```bash
curl -fsSL https://claude.ai/install.sh | bash   # then run `claude` once: sign in, pick a theme, quit
brew install codex && codex login                # if you copied Codex history
which claude codex; grep -l 'PATH' ~/.zprofile ~/.zshrc 2>/dev/null   # note where PATH is set (#2075)
```

Check: `claude --resume` in one of the copied folders lists your conversations. **Don't** install Node, `gh` or anything else for Arugula. To test *Move here*, leave `claude` running in Terminal.app in one copied repo, and (if you have Codex history) `codex resume <id>` in another.

### Prep (before the clock)
The runner does each row it can before it starts the clock, and lists the rest for you.

| # | Prep | Done when | Who |
|---|---|---|---|
| p1 | The VM's user has your host's short name (`id -un` on the host) and may ssh in (step 0). | `ssh <you>@$(tart ip rehearsal) id -un` answers your host's short name. | |
| p2 | Copy history in: `./copy-history.sh --to tart:rehearsal:<you> --repos <repo1>,<repo2> --days 14 --clone-repos` (step 1). | `claude --resume` in a copied folder lists your conversations. | |
| p3 | Hooks and auto mode as a7 expects: no `arugula` hooks in the VM user's `~/.claude/settings.json`, and its `permissions.defaultMode` not `auto`. | A shell command in a pane stops at Claude's permission prompt. | |
| p4 | Log in as `<you>` once in the VM window and click through Setup Assistant (skip the Apple Account). | The home folder exists. | tester |
| p5 | Install Claude Code (and Codex) in the VM and sign in (step 2). | `claude` starts signed in, as `<you>`. | tester |
| p6 | Record the screen: in the desktop app, **Record…** › **Record this Mac's screen** on the call bar (allow macOS's Screen Recording prompt the first time). Or open ⌘⇧5, set Options › Save to › Other Location… to Movies/Arugula, record the entire screen as the clock starts, then press **Record…** on the call bar and pick this Mac. | The recording is saving to `~/Movies/Arugula`. | Tester |

### 3 · Step (a): no account, own conversation in a pane (clock: 2 min)
**Known gaps** (filed today by the #2070 audit) are marked ⚠. When you hit one, write down its time and carry on with the workaround. Post only what differs from the row.

| # | Do | You should see | Snag if |
|---|---|---|---|
| a1 | **Start the timer.** In Safari in the VM, open **arugula.io** and click the big **Download** button. | It downloads `arugula-desktop-macos-arm64.dmg`. Safari doesn't tell the chip, so the page also offers Intel beside the button. | The button names the wrong file or platform, or there's a sign-up wall. |
| a2 | Open the .dmg, drag **Arugula** to Applications, then open it from Applications. | One macOS question: *"Arugula" is an app downloaded from the Internet* → **Open**. The app is notarized. | *Not Opened*, *Open Anyway*, a password prompt, a hang with no window (#315), or a second dialog. |
| a3 | Look at the first window. | **Your work**: your copied conversations, grouped by repo, newest first, each with its first prompt and last message. The one running in Terminal is marked live. **No modal, no tour, no sign-in page.** ⚠ **#2074:** today it opens on a bare shell session instead. Open **Go to… › Your work…** and time how long finding it takes you. | Getting started opens, a sign-in page shows first, the list is empty or missing Codex, or anything asks for a setting or an install. |
| a4 | Click **Continue here** on a conversation that isn't live. | A terminal pane in that repo running `claude --resume <id>` (or `codex resume <id>`), showing the conversation as you left it. ⚠ **#2075:** if `claude`/`codex` is on PATH only through `~/.zshrc`, the tab says `command not found` (exit 127). ⚠ **#2080:** the same raw error if it isn't installed. | An agent block or an adapter/npm/Node step, a missing-folder error, the wrong folder, or a blank pane. Claude's own *trust this folder* question is Claude's, not ours: note it but don't count it. |
| a5 | **Stop the timer** when the conversation is running in the pane. Type one prompt to prove it works. | It answers. | Over 2 min in total from a1. |
| a6 | Click the **live** conversation. | *"Running in Terminal. Move here?"* → **Move here** stops it in Terminal and continues it in a pane. ⚠ **#2079:** a live **Codex** conversation isn't seen as live on macOS, so it offers plain Continue here. Don't press it: two writers would share one rollout. | It doesn't say where it runs, says "another terminal", or leaves both running. |
| a7 | Ask Claude in the pane to run a shell command, so it stops at a permission prompt. | A chip on the pane: **Answer these from anywhere** · *Turn on*. Press it: hooks get installed, and the next prompt is a card. | No chip, or Turn on asks for something more. |
| a8 | Leave a prompt waiting, switch to another app in the VM for **5+ min**, then come back. | A toast: *This waited N min for you. Get this on your phone* · **Sign in**. It shows once a day. | Nothing after 5 min away. |

### 4 · Step (b): sign in, the same work on the Overview
| # | Do | You should see | Snag if |
|---|---|---|---|
| b1 | Press **Sign in** on the a8 toast. Use GitHub or a passkey, with a new account (or a test account that has never had a machine). | One click to Arugula cloud, then back in the app. No device approval or code. ⚠ **#2076:** without the toast there's no Sign in on the page. The other ways in are **Go to… › Help › Getting started › Connect to Arugula cloud** and the app's **Daemon menu › Join…**. | A browser loop, a code to type, an approval step, or the app not coming back to the front. |
| b2 | Look at where you land, then at your personal project's Overview. | **The same Your work list**, under this machine's name, with the live pane shown. Your chief of staff is one click away. ⚠ **#2077:** you land on the **Projects** list first: click your personal project. ⚠ **#2078:** the Overview has no Your work today (it shows "0 working · 0 failing · 0 done today", No open boards). Screenshot it. | An empty Overview that leaves you unsure where your work went: that is the point of #2078, so note how it feels. |
| b3 | Open the machine (Machines) and a conversation there. | It opens the same pane on this machine. | It opens a new one or fails. |

### 5 · Step (c): the phone
| # | Do | You should see | Snag if |
|---|---|---|---|
| c1 | Leave a pane waiting at a permission prompt in the VM. On your phone, open **app.arugula.io** and sign in as the same account. | This machine, and the waiting pane as a card you can answer. | It asks for Tailscale, the machine is offline, there's no card, or typing is refused without saying why. |
| c2 | Answer it on the phone. | The pane in the VM moves on. | The answer doesn't arrive, or arrives twice. |

### After the run
Stop the recording. Post the recording, the filled timing sheet and the snag posts on #2071 (see *Snags*), then link the recording on #1408. To run it again: `tart delete rehearsal` and clone again, which is quick once the image is cached.
