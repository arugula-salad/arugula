---
schema: 1
id: "aru-147"
title: "On a desktop, Arugula installs from the download, never a pasted script"
state: "decided"
area: "Build and release"
source:
  via: "cli"
  harness: "claude-code"
question: "Add a machine, the README and the site gave `curl -fsSL https://arugula.io/install.sh | sh` (and `irm https://arugula.io/install.ps1 | iex` on Windows) as the way to install. On a demo call, a friend's Mac raised a security alert after the curl install; the site's download button raised none. What do we point a person on a desktop at?"
options:
  - id: "a"
    label: "The download button, with Homebrew second; no pasted script where a download works"
    how: "On macOS and Windows, Add a machine and the README lead with the app's download (the site's links), with Homebrew as a secondary link. The install script is only for a machine without a screen, which has no download button, labelled as the server route."
    tradeoff: "A download is more clicks than a pasted line, and the Windows installer isn't signed yet, so SmartScreen asks once."
  - id: "b"
    label: "Keep the pasted command, with the download beside it"
    how: "As it was: the command first, the download and Homebrew as alternatives."
    tradeoff: "It teaches people to pipe a website into a shell, and security tools flag that."
supersedes: []
choice:
  option: "a"
  reason: "A friend of Aaron's ran the curl command on a demo call and his Mac raised a security alert; the download button raised none. Piping a website into a shell is what security tools, and careful people, are taught to distrust, and the notarized app needs no such trust. Aaron and Jake, on a call on 2026-12-14."
rejected:
  - option: "b"
    why: "It's what raised the alert."
evidence:
  - title: "Arugula #2280"
    url: "https://app.arugula.io/issues/iss_b4e871429b3213add99698ebe8f44938"
decided_by: "aaronbiller"
decided_on: "2026-12-14"
reviews: []
constrains:
  - "path:web/src/shell/trust/machines.tsx"
  - "path:README.md"
---

# On a desktop, Arugula installs from the download, never a pasted script

We don't direct people to `curl | sh` or `irm | iex` where a download button
works. On a demo call a friend of Aaron's installed with
`curl -fsSL https://arugula.io/install.sh | sh` and his Mac raised a security
alert; downloading the app with the site's button raised none. Piping a
website into a shell asks a person to trust whatever that URL serves at that
moment, which is what security tools flag; the Mac app is signed and
notarized, and every download has a SHA-256 and a minisign signature.

- **On macOS and Windows**, Add a machine and the README lead with the app's
  download, the same links as arugula.io's button, with Homebrew as a
  secondary link. Neither shows a pasted install command for a desktop.
- **A machine without a screen** (a Linux server, a cloud box) has no download
  button, and that's where the install script is the route:
  `curl -fsSL https://arugula.io/install.sh | sh`, labelled as the server
  route, with no download-then-run step. Aaron: "the curl command is fine for
  cases where it's not a desktop. That specific case is where we would use a
  curl command." Add a machine keeps it in one constant, `SERVER_INSTALL`.
- **arugula.io's** download section is the site's, in arugula-salad/site.

Not yet known: which security tool raised the alert, and on which OS
version.

Where: `web/src/shell/trust/machines.tsx` (`AddMachine`), README.md's Install.
From: Arugula #2280, and Aaron on calls on 2026-12-14 (staff room seq 1159–1161;
the server route, seq 1164–1165).
