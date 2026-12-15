#!/usr/bin/env bash
# Tests scripts/ci-apt-sources (Arugula #2183) against a stand-in /etc/apt
# holding what GitHub's ubuntu-24.04 images ship: Ubuntu's own sources
# (deb822 through apt-mirrors.txt, ports for arm64, a security .list) stay;
# packages.microsoft.com and the other third-party ones go to
# sources.list.d-off, and a file mixing the two goes too. A commented-out
# third-party line and a file with no URIs stay. --dry-run moves nothing.
#
#   scripts/tests/ci-apt-sources.sh
set -euo pipefail

script=$(cd "$(dirname "$0")/.." && pwd)/ci-apt-sources
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
bad() { printf 'FAIL  %s\n' "$*"; fail=1; }
ok() { printf 'ok    %s\n' "$*"; }

apt() { # a fresh stand-in /etc/apt at $tmp/apt
  rm -rf "$tmp/apt"
  d=$tmp/apt/sources.list.d
  mkdir -p "$d"
  cat >"$d/ubuntu.sources" <<'EOF'
Types: deb
URIs: mirror+file:/etc/apt/apt-mirrors.txt
Suites: noble noble-updates noble-backports
Components: main universe restricted multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg

Types: deb
URIs: http://security.ubuntu.com/ubuntu/
Suites: noble-security
Components: main universe restricted multiverse
EOF
  cat >"$d/ports.sources" <<'EOF'
Types: deb
URIs: http://ports.ubuntu.com/ubuntu-ports/ http://azure.ports.ubuntu.com/ubuntu-ports/
Suites: noble
Components: main
EOF
  echo 'deb [arch=amd64] http://mirrors.edge.kernel.org/ubuntu/ noble main' >"$d/kernel.list"
  echo 'deb [arch=amd64,arm64,armhf] https://packages.microsoft.com/ubuntu/24.04/prod noble main' >"$d/microsoft-prod.list"
  echo 'deb [arch=amd64 signed-by=/usr/share/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main' >"$d/github_git-lfs.list"
  cat >"$d/azure-cli.sources" <<'EOF'
Types: deb
URIs: https://packages.microsoft.com/repos/azure-cli/
Suites: noble
Components: main
EOF
  printf '%s\n' 'deb http://archive.ubuntu.com/ubuntu noble main' 'deb http://ppa.launchpadcontent.net/x/y/ubuntu noble main' >"$d/mixed.list"
  echo '# deb https://packages.microsoft.com/ubuntu/24.04/prod noble main' >"$d/commented.list"
  : >"$d/empty.sources"
}
names() { [ -d "$1" ] || return 0; find "$1" -mindepth 1 -maxdepth 1 -exec basename {} \; | sort | tr '\n' ' '; }
check() { # NAME, then a test command: ok NAME when it passes
  local name=$1; shift
  if "$@"; then ok "$name"; else bad "$name"; fi
}

apt
if out=$("$script" --dry-run "$tmp/apt" 2>&1); then :; else bad "dry run: exit $?: $out"; fi
check "--dry-run moves nothing" [ "$(names "$tmp/apt/sources.list.d")" = "azure-cli.sources commented.list empty.sources github_git-lfs.list kernel.list microsoft-prod.list mixed.list ports.sources ubuntu.sources " ]
check "--dry-run makes no sources.list.d-off" [ ! -e "$tmp/apt/sources.list.d-off" ]
case "$out" in *microsoft-prod.list*packages.microsoft.com*) ok "--dry-run says what it would set aside" ;; *) bad "--dry-run said: $out" ;; esac

if out=$("$script" "$tmp/apt" 2>&1); then :; else bad "exit $?: $out"; fi
want_on="commented.list empty.sources kernel.list ports.sources ubuntu.sources "
want_off="azure-cli.sources github_git-lfs.list microsoft-prod.list mixed.list "
check "Ubuntu's sources stay: $(names "$tmp/apt/sources.list.d")" [ "$(names "$tmp/apt/sources.list.d")" = "$want_on" ]
check "third-party sources set aside: $(names "$tmp/apt/sources.list.d-off")" [ "$(names "$tmp/apt/sources.list.d-off")" = "$want_off" ]
check "says each one" [ "$(grep -c 'set aside' <<<"$out")" = 4 ]

if out=$("$script" "$tmp/apt" 2>&1) && [ -z "$out" ]; then ok "a second run has nothing to do"; else bad "second run: $out"; fi
if "$script" "$tmp/nothing" >/dev/null 2>&1; then ok "no sources.list.d: nothing to do"; else bad "no sources.list.d: exit $?"; fi

exit $fail
