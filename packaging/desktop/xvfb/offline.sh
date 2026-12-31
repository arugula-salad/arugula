#!/usr/bin/env bash
# Arugula #2433 on Linux, in the Xvfb container (`just desktop-xvfb
# offline`): a signed-in app ($1, a debug build) whose control doesn't
# answer shows this machine's page (the daemon, $2) with a notice, and goes
# back to control's page on its own once it answers. With a stand-in
# control (fake-control.py --pages) that's stopped (a refused connection)
# or answers 503 (DIR/down, as Fly's proxy does for an app that's down).
#
# The daemon's page is the real one. A test script in every page
# (ARUGULA_TEST_SCRIPT, debug builds) tells a second stand-in, the
# reporter, whether the daemon's page carries the notice and what it says.
#
# 1. Launched with control refused: the window shows the daemon's page,
#    with the notice.
# 2. Control starts: the window goes to control's page by itself.
# 3. Control answers 503 while the app runs: the window goes to the
#    daemon's page, with the notice; and back once control answers.
# 4. Launched again with control answering 503: the window opens on the
#    daemon's page with the notice, and so does a second window (a second
#    launch); both go back to control's page once it answers.
set -euo pipefail
app=$1
daemon=$2
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
state=$work/state
cpages=$work/control
rpages=$work/reporter
export HOME=$work/home
mkdir -p "$state" "$HOME" "$cpages/cmd" "$rpages/cmd"
pids=()
app_pid=
control_pid=
trap 'kill "${pids[@]}" $app_pid $control_pid 2>/dev/null || true; [ "${ok:-}" = 1 ] || { echo "--- app"; tail -60 "$work/app.log"; echo "--- daemon"; tail -20 "$work/daemon.log"; echo "--- control"; tail -40 "$work/control.log" 2>/dev/null; echo "--- reporter"; tail -40 "$work/reporter.log" 2>/dev/null; }' EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }
wait_for() {
  local until=$((SECONDS + $1)); shift
  until "$@"; do
    [ $SECONDS -lt $until ] || return 1
    sleep 0.2
  done
}
windows() { xdotool search --onlyvisible --name '^Arugula$' 2>/dev/null || true; }
has_window() { [ -n "$(windows)" ]; }
windows_are() { [ "$(windows | wc -l)" -eq "$1" ]; }
# How many times the daemon's page said its notice is NOTICE (none, says:
# the plain words, other) since the reporter's log was last emptied.
local_pages() { grep -s "^report .* what=local notice=$1 " "$work/reporter.log" | wc -l; }
local_pages_are() { [ "$(local_pages "$1")" -ge "$2" ]; }
# How many times control's page loaded since its log was last emptied.
control_pages() { grep -s "^report 127.0.0.1:$port what=loaded origin=$control path=/" "$work/control.log" | wc -l; }
control_pages_are() { [ "$(control_pages)" -ge "$1" ]; }
fresh() { : >"$work/reporter.log"; : >"$work/control.log"; }
# With SHOTS (a directory), the screen as NAME.png, for a pull request's
# pictures (through GDK, which Nautilus brings).
shot() {
  [ -n "${SHOTS:-}" ] || return 0
  sleep 1.5
  python3 -c 'import sys, gi; gi.require_version("Gdk", "3.0"); from gi.repository import Gdk
w = Gdk.get_default_root_window(); Gdk.pixbuf_get_from_window(w, 0, 0, w.get_width(), w.get_height()).savev(sys.argv[1], "png", [], [])' \
    "$SHOTS/$1.png" || echo "no shot $1" >&2
}

Xvfb :99 -screen 0 1280x900x24 -nolisten tcp >/dev/null 2>&1 &
pids+=($!)
export DISPLAY=:99
wait_for 10 xdpyinfo >/dev/null 2>&1 || fail "no X server"
eval "$(dbus-launch --sh-syntax)"
pids+=("$DBUS_SESSION_BUS_PID")
openbox >/dev/null 2>&1 &
pids+=($!)

python3 "$here/fake-control.py" "$work/reporter-port" "$work/reporter.log" --pages "$rpages" &
pids+=($!)
wait_for 10 test -s "$work/reporter-port" || fail "the reporter didn't start"
reporter=http://127.0.0.1:$(cat "$work/reporter-port")
port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
control=http://127.0.0.1:$port
echo '{}' >"$cpages/control.json"
start_control() {
  rm -f "$work/control-port"
  FAKE_CONTROL_PORT=$port python3 "$here/fake-control.py" "$work/control-port" "$work/control.log" --pages "$cpages" &
  control_pid=$!
  wait_for 10 test -s "$work/control-port" || fail "the stand-in control didn't start on $port"
}

RUST_LOG=arugulad=info "$daemon" --listen 127.0.0.1:0 --state-dir "$state" --shell "bash --norc --noprofile" \
  --no-manager-env --tailscale-socket /nonexistent/sock >"$work/daemon.log" 2>&1 &
pids+=($!)
wait_for 20 test -s "$state/listen" || fail "the daemon didn't start"
dport=$(sed 's/.*://' "$state/listen")

cat >"$work/test.js" <<EOF
if (location.port === "$dport") {
  let last = null;
  setInterval(() => {
    const n = document.getElementById("arugula-offline");
    const now = !n ? "none" : n.textContent.includes("Can't reach Arugula's servers.") ? "says" : "other";
    if (now === last) return;
    last = now;
    const q = new URLSearchParams({ what: "local", notice: now, path: location.pathname });
    fetch("$reporter/report?" + q, { mode: "no-cors" }).catch(() => {});
  }, 300);
}
EOF

# Joined to control (ARUGULA_CONTROL, for tests) and signed in there.
mkdir -p "$HOME/.config/io.arugula.desktop"
echo "{\"signed_in\": {\"$control\": true}}" >"$HOME/.config/io.arugula.desktop/cloud.json"
# The app in place of the shell it runs in (so its pid is the app's):
# `run_app &`, or `(run_app)` for a second launch.
run_app() {
  exec env ARUGULA_STATE_DIR=$state ARUGULA_CONTROL=$control ARUGULA_OPEN_LOG=$work/opened ARUGULA_NO_DAEMON_UPGRADE=1 \
    ARUGULA_DESKTOP_SETTINGS=$work/desktop.json ARUGULA_TEST_SCRIPT=$work/test.js \
    WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 \
    "$app" >>"$work/app.log" 2>&1
}
start_app() {
  run_app &
  app_pid=$!
  wait_for 90 has_window || fail "the app's window never showed"
}
stop_app() {
  kill "$app_pid" 2>/dev/null || true
  wait "$app_pid" 2>/dev/null || true
  app_pid=
}

# 1. Launched with control refused.
start_app
wait_for 60 local_pages_are says 1 || fail "with control refused, the window never showed the daemon's page with the notice"
grep -qF "can't reach $control" "$work/app.log" || fail "the app never said it can't reach $control"
[ "$(local_pages other)" = 0 ] || fail "the notice says something else"
shot refused
echo "ok: launched with control refused, the window shows this machine's page, saying it can't reach Arugula's servers"

# 2. Control starts: back to its page.
fresh
start_control
wait_for 30 control_pages_are 1 || fail "control answers, but the window never went back to its page"
shot back
echo "ok: once control answers, the window goes back to control's page by itself"

# 3. Control answers 503 while the app runs, then answers again.
fresh
touch "$cpages/down"
wait_for 60 local_pages_are says 1 || fail "with control answering 503, the window never went to the daemon's page with the notice"
grep -q "^GET /control.json" "$work/control.log" || fail "the app never asked control"
shot down-503
echo "ok: control answering 503 while the app runs: the window goes to this machine's page, with the notice"
fresh
rm "$cpages/down"
wait_for 30 control_pages_are 1 || fail "control answers again, but the window stayed on the daemon's page"
echo "ok: and back to control's page once it answers"

# 4. Launched again, and a second window, with control answering 503.
stop_app
touch "$cpages/down"
fresh
start_app
wait_for 60 local_pages_are says 1 || fail "launched with control answering 503, the window never showed the daemon's page with the notice"
(run_app)
wait_for 30 windows_are 2 || fail "a second launch made $(windows | wc -l) windows, not 2"
wait_for 30 local_pages_are says 2 || fail "a second window while control is down didn't open on the daemon's page with the notice"
echo "ok: launched again while control answers 503, the window opens on this machine's page, and a new window too, each with the notice"
fresh
rm "$cpages/down"
wait_for 30 control_pages_are 2 || fail "control answers again, but $(control_pages) of the 2 windows went back to its page"
echo "ok: and both go back to control's page once it answers"
ok=1
