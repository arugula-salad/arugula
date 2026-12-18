#!/usr/bin/env bash
# Arugula #2398 on Linux, in the Xvfb container (`just desktop-xvfb first`):
# the app ($1, a debug build) on a machine with no daemon installs the one
# it carries (`arugulad install`, under the systemctl stand-in), and its
# setup page says what it put here and waits for Next:
#
#   - while it installs, the page names arugulad and arugula;
#   - once the daemon answers, it says Arugula is ready and stays there:
#     the window doesn't move on by itself;
#   - Next takes the window to Your work.
# shellcheck disable=SC2329 # run through wait_for
set -euo pipefail
app=$1
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
export HOME=$work/home
mkdir -p "$HOME" "$work/bin"
cp "$here/systemctl" "$work/bin/systemctl"
export PATH=$work/bin:$PATH
pids=()
failed=0
report() {
  echo "--- app"; grep -v "watching the daemon" "$work/app.log" | tail -40
  echo "--- daemon"; tail -20 "$HOME/arugulad.log" 2>&1
  echo "--- what the page showed"; tail -3 "$work/labels" 2>&1
  echo "--- installed"; ls -la "$HOME/.local/bin" "$HOME/.config/systemd/user" 2>&1
}
trap 'kill "${pids[@]}" 2>/dev/null || true; systemctl --user stop arugulad.service || true; [ "$failed" = 0 ] || report || true' EXIT

ok() { echo "[first] ok: $1"; }
bad() { echo "[first] FAIL: $1" >&2; failed=1; }
wait_for() {
  local until=$((SECONDS + $1)); shift
  until "$@"; do
    [ $SECONDS -lt $until ] || return 1
    sleep 0.5
  done
}
# The page shows LABEL, as AT-SPI sees it.
shows() { "$here/click.py" --box arugula "$1" 2 >/dev/null 2>>"$work/labels"; }
# The page's text has every one of these.
says() { "$here/says.py" arugula "$@" 2>>"$work/labels"; }
# Something answers at the daemon's default address (without its token,
# with a refusal).
answers() { curl -s -o /dev/null -m 2 http://127.0.0.1:7681/api/host; }

Xvfb :99 -screen 0 1280x900x24 -nolisten tcp >/dev/null 2>&1 &
pids+=($!)
export DISPLAY=:99
wait_for 10 xdpyinfo >/dev/null 2>&1 || { echo "no X server" >&2; exit 1; }
eval "$(dbus-launch --sh-syntax)"
pids+=("$DBUS_SESSION_BUS_PID")

! answers || { echo "something already answers at 127.0.0.1:7681" >&2; exit 1; }
ARUGULA_NO_DAEMON_UPGRADE=1 RUST_LOG=arugulad=info WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 \
  WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 "$app" >"$work/app.log" 2>&1 &
pids+=($!)

if wait_for 90 says arugulad arugula "the daemon" "the command line"; then
  ok "the setup page names arugulad and arugula"
else
  bad "the setup page doesn't name arugulad and arugula"
fi
if wait_for 90 answers && test -x "$HOME/.local/bin/arugulad"; then
  ok "the app installed the daemon it carries, and it answers"
else
  bad "no installed daemon answers: $(grep -i arugula "$work/app.log" | tail -3)"
  exit 1
fi
if wait_for 30 shows "Arugula is ready"; then
  ok "the page says Arugula is ready"
else
  bad "the page never said Arugula is ready"
fi
# Long enough for the window to have moved on, as it did before #2398.
sleep 5
if shows "Next" && ! shows "Your work"; then
  ok "it waits for Next"
else
  bad "the window moved on without Next"
fi
"$here/click.py" arugula Next 10 || bad "couldn't click Next"
if wait_for 60 shows "Your work"; then
  ok "Next goes to Your work"
else
  bad "Next didn't go to Your work"
fi
exit $failed
