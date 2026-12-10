#!/usr/bin/env bash
# The desktop app on Linux (M46, M47), in the Xvfb container (`just
# desktop-xvfb app`): the app ($1, a debug build), a daemon ($2) and its
# CLI ($3), under Openbox (a window manager, for minimize, maximize and
# moving the window).
#
#   keys      every chord reaches the page: Ctrl-W, T, N, Q, Tab, F1, F10
#             (GTK's menu key) and Alt as Meta arrive in the pane as bytes
#   titlebar  the window has no decorations; the client's bar moves it
#             (drag), and its own buttons maximize and minimize it
#   bare      #316: a page with no drag markup (as an old daemon's) still
#             moves by its top strip, and a double-click there maximizes
#   links     `arugula-desktop 'arugula://open?cwd=DIR'` (what the
#             .desktop file's x-scheme-handler runs) opens a tab in DIR in
#             the running app and shows it; `arugula://pane/%N` shows pane N
#   hotkey    off by default (Ctrl+Alt+Space does nothing); on
#             (desktop.json), it hides the focused window and brings it back
#   nautilus  M47: with the packages' .desktop file claiming arugula://
#             and their Nautilus extension, a right-click on a folder in
#             Nautilus, *Open in Arugula*, opens a tab there in the running
#             app and shows it; so does the same item on a folder's
#             background
#
# Claims run in that order, all on one X server, Openbox and daemon; name
# some to run only those (`just desktop-xvfb app nautilus`). nautilus is
# last so the others run as they did before it joined them: before it
# installs the .desktop file and opens Nautilus's windows. KEEP=1 leaves
# everything running afterwards (for a look with xdotool and xwd).
set -euo pipefail
app=$1
daemon=$2
cli=$3
shift 3
claims=("$@")
[ ${#claims[@]} -gt 0 ] || claims=(keys titlebar bare links hotkey nautilus)
here=$(cd "$(dirname "$0")" && pwd)
desktop_dir=$(cd "$here/../../../crates/desktop" && pwd)
work=$(mktemp -d)
state=$work/state
export HOME=$work/home REC_DIR=$work/rec
mkdir -p "$state" "$HOME" "$REC_DIR"
pids=()
app_pid=
failed=0
trap 'kill "${pids[@]}" $app_pid 2>/dev/null || true; [ "$failed" = 0 ] && [ "${done_:-}" = 1 ] || { echo "--- app"; tail -60 "$work/app.log"; echo "--- daemon"; tail -40 "$work/daemon.log"; }' EXIT

ok() { echo "[app $1] ok${2:+: $2}"; }
bad() { echo "[app $1] FAIL: $2" >&2; failed=1; }
wait_for() {
  local until=$((SECONDS + $1)); shift
  until "$@"; do
    [ $SECONDS -lt $until ] || return 1
    sleep 0.2
  done
}
. "$here/drag.sh"
# The window's geometry (X, Y, WIDTH, HEIGHT), and conditions on it.
geometry() { eval "$(xdotool getwindowgeometry --shell "$1")"; }
placed() { geometry "$1"; [ "$X" = 100 ] && [ "$Y" = 100 ] && [ "$WIDTH" = 1000 ] && [ "$HEIGHT" = 700 ]; }
maximized() { geometry "$1"; [ "$WIDTH" -ge 1270 ] && [ "$HEIGHT" -ge 850 ]; }
restored() { geometry "$1"; [ "$WIDTH" -lt 1270 ]; }
iconic() { xprop -id "$1" WM_STATE 2>/dev/null | grep -qi iconic; }
# Where the page has LABEL ($1) on the screen as WebKit lays it out now,
# through AT-SPI (click.py --box): sets BX, BY, BW and BH.
box() {
  local b
  b=$("$here/click.py" --box arugula "$1" 2 2>/dev/null) || return 1
  read -r BX BY BW BH <<<"$b"
}
# The page has laid out at window $1's size: its window buttons
# (minimize, maximize, close, 40 wide) end at the window's right edge, in
# its top strip. The window takes a new size first and the page lays out
# at it later, on a loaded machine seconds later: until then a click put
# where the window's size says lands on whatever the old layout has there
# (#295: the minimize button's place at 1000 wide is in the middle of the
# 1280-wide page's header).
laid_out() {
  box Minimize || return 1
  geometry "$1"
  local dx=$((BX - (X + WIDTH - 120))) dy=$((BY - Y))
  [ "$dx" -ge -2 ] && [ "$dx" -le 2 ] && [ "$dy" -ge -2 ] && [ "$dy" -le 20 ]
}
# Click window $1's own button $2 (Minimize, Maximize) where the page has
# it, once the page is laid out at the window's size.
click_button() {
  wait_for 30 laid_out "$1" || return 1
  box "$2" || return 1
  xdotool mousemove $((BX + BW / 2)) $((BY + BH / 2)) click 1
}

Xvfb :99 -screen 0 1280x900x24 -nolisten tcp >/dev/null 2>&1 &
pids+=($!)
export DISPLAY=:99
wait_for 10 xdpyinfo >/dev/null 2>&1 || { echo "no X server" >&2; exit 1; }
# One session bus for every launch: single-instance hands a second
# launch's link to the first over it.
eval "$(dbus-launch --sh-syntax)"
pids+=("$DBUS_SESSION_BUS_PID")
openbox >/dev/null 2>&1 &
pids+=($!)

chmod +x "$here/recorder.sh" 2>/dev/null || true
RUST_LOG=arugulad=info,arugula_mux=info "$daemon" --listen 127.0.0.1:0 --state-dir "$state" --shell "$here/recorder.sh" \
  --no-manager-env --tailscale-socket /nonexistent/sock >"$work/daemon.log" 2>&1 &
pids+=($!)
wait_for 20 test -s "$state/listen" || { echo "the daemon didn't start" >&2; exit 1; }
il() { "$cli" --socket "$state/sock" "$@"; }

launch_app() {
  ARUGULA_STATE_DIR=$state ARUGULA_NO_DAEMON_UPGRADE=1 ARUGULA_DESKTOP_SETTINGS=$work/desktop.json \
    WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 \
    "$app" >>"$work/app.log" 2>&1 &
  app_pid=$!
  wait_for 90 window >/dev/null || { echo "the app's window never showed" >&2; exit 1; }
}
start_app() {
  launch_app
  # The client is up once it has opened a tab and sized it.
  wait_for 60 sized_panes_at_least 1 || { echo "the window never showed a pane" >&2; exit 1; }
  sleep 1
  # Nothing opens over a new profile's first screen (Getting started waits
  # to be asked): focus the window, and send no keys a pane would record.
  xdotool windowactivate --sync "$(window)"
  sleep 0.5
}
stop_app() {
  kill "$app_pid" 2>/dev/null || true
  wait "$app_pid" 2>/dev/null || true
  app_pid=
}
# The app's window (visible), by its title.
window() { xdotool search --onlyvisible --name '^Arugula$' 2>/dev/null | head -1; }
# Pane ids.
panes() { il --json ls | python3 -c 'import json, sys; [print(p["id"]) for p in json.load(sys.stdin)]'; }
# The recorder that started in $1, and its size ("rows cols").
rec_in() { grep -lxF "$1" "$REC_DIR"/*/cwd 2>/dev/null | head -1 | xargs -r dirname; }
# Conditions for wait_for, which runs its command again each time.
more_panes_than() { [ "$(panes | wc -l)" -gt "$1" ]; }
sized_in() { [ -n "$(size_in "$1")" ]; }
no_window() { [ -z "$(window)" ]; }
has_window() { [ -n "$(window)" ]; }
started_in() { [ -n "$(rec_in "$1")" ]; }
size_in() { local r; r=$(rec_in "$1"); [ -n "$r" ] && cat "$r/size" 2>/dev/null; }
# A window has shown it: a client sized its tab (a new pane is 24 80).
shown_in() { local z; z=$(size_in "$1"); [ -n "$z" ] && [ "$z" != "24 80" ]; }
sized_panes_at_least() { [ "$(cat "$REC_DIR"/*/size 2>/dev/null | grep -vcx '24 80')" -ge "$1" ]; }
newest_recording() { ls -td "$REC_DIR"/*/ 2>/dev/null | head -1; }
click_terminal() {
  local w; w=$(window)
  eval "$(xdotool getwindowgeometry --shell "$w")"
  xdotool mousemove --window "$w" $((WIDTH / 2)) $((HEIGHT / 2)) click 1
}

claim_keys() {
  local rec; rec=$(newest_recording)
  [ -n "$rec" ] || { bad keys "no recording pane"; return; }
  click_terminal
  sleep 0.5
  : >"$rec/keys"
  xdotool key --delay 80 ctrl+w ctrl+t ctrl+n ctrl+q Tab F1 F10 alt+x
  sleep 1.5
  # ^W ^T ^N ^Q, Tab, F1 (ESC O P), F10 (ESC [ 2 1 ~), Alt-x (ESC x).
  local got want=17140e11091b4f501b5b32317e1b78
  got=$(od -An -tx1 -v "$rec/keys" | tr -d ' \n')
  if [ "$got" = "$want" ]; then
    ok keys "Ctrl-W, T, N, Q, Tab, F1, F10 and Alt-x reached the pane ($got)"
  else
    bad keys "the pane got $got, want $want"
  fi
}

claim_titlebar() {
  local w; w=$(window)
  local hints; hints=$(xprop -id "$w" _MOTIF_WM_HINTS 2>/dev/null || true)
  # flags, functions, decorations, ...: decorations 0 means none.
  if echo "$hints" | grep -qE '= 0x2, 0x0, 0x0|= 2, 0, 0'; then
    ok titlebar "no decorations ($hints)"
  else
    bad titlebar "the window has decorations: ${hints:-no _MOTIF_WM_HINTS}"
  fi
  xdotool windowsize "$w" 1000 700 windowmove "$w" 100 100
  wait_for 10 placed "$w" || bad titlebar "the window didn't take 1000x700 at 100,100 (${WIDTH}x$HEIGHT at $X,$Y)"
  # And the page has laid out at it, which on a loaded machine comes well
  # after the window took it (laid_out).
  wait_for 30 laid_out "$w" ||
    bad titlebar "the page didn't lay out at ${WIDTH}x$HEIGHT (its minimize button at ${BX:-?},${BY:-?})"
  # Drag the header's empty middle (.k-top-fill) right and down: between
  # the header's crumbs (machine, session, tab: one nav, "Where you are",
  # since #1443; the machine's views bar went in Lift 6a, #1483) and Go to… (the
  # command palette's button, named Commands, before Lift 3, #1479: its
  # words, and its chord where that shows at this width), where the page
  # has them. Not a fixed point: the session's name is two
  # random words, and the longest ("wandering thistle") put its menu
  # button on the one this used, 420 (#295).
  local left mid
  if { box "Where you are" || box "This machine"; } && left=$((BX + BW)) && { box "Go to…" || box "Go to… Ctrl+K"; }; then
    mid=$(((left + BX) / 2 - X))
  else
    bad titlebar "no crumbs or Go to… in the header"
    mid=$((WIDTH / 2 - 80))
  fi
  drag "$w" "$mid" 16
  if dragged; then
    ok titlebar "dragging the bar at $mid moved the window from $x0,$y0 to $X,$Y$(pressed)"
  else
    bad titlebar "dragging the bar at $mid left the window at $X,$Y (was $x0,$y0)"
  fi
  # The client's buttons, where the page has them once it has laid out at
  # the window's size (click_button): maximize, maximize again, minimize.
  click_button "$w" Maximize || bad titlebar "no maximize button laid out at ${WIDTH}x$HEIGHT"
  if wait_for 10 maximized "$w"; then
    ok titlebar "its maximize button filled the screen (${WIDTH}x$HEIGHT)"
  else
    bad titlebar "after its maximize button the window is ${WIDTH}x$HEIGHT"
  fi
  click_button "$w" Maximize || bad titlebar "no maximize button laid out at ${WIDTH}x$HEIGHT"
  wait_for 10 restored "$w" || bad titlebar "its maximize button again left the window ${WIDTH}x$HEIGHT"
  click_button "$w" Minimize || bad titlebar "no minimize button laid out at ${WIDTH}x$HEIGHT"
  if wait_for 10 iconic "$w"; then
    ok titlebar "its minimize button minimized it"
  else
    bad titlebar "after its minimize button: $(xprop -id "$w" WM_STATE | tr '\n' ' ')"
  fi
  xdotool windowactivate --sync "$w" 2>/dev/null || xdotool windowmap "$w"
  sleep 1
}

# The app on a plain page with no drag markup and no client (#316): a
# stand-in for an old daemon, at ARUGULA_URL. Then back to the daemon.
claim_bare() {
  stop_app
  local site=$work/bare
  mkdir -p "$site"
  printf '<!doctype html><title>bare</title><body style="margin:0;background:#444"><p style="margin:80px">no drag markup</p></body>\n' >"$site/index.html"
  python3 -m http.server 7799 --bind 127.0.0.1 -d "$site" >"$work/bare.log" 2>&1 &
  local srv=$!
  pids+=("$srv")
  ARUGULA_URL=http://127.0.0.1:7799 ARUGULA_LOCAL_TOKEN_FILE=$work/no-token ARUGULA_STATE_DIR=$work/bare-state \
    ARUGULA_DESKTOP_SETTINGS=$work/desktop.json \
    WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1 \
    "$app" >>"$work/app.log" 2>&1 &
  app_pid=$!
  if ! wait_for 90 has_window || ! wait_for 20 grep -q 'GET / ' "$work/bare.log"; then
    bad bare "the app never showed the plain page"
  else
    sleep 2
    local w; w=$(window)
    xdotool windowsize "$w" 1000 700 windowmove "$w" 100 100
    wait_for 10 placed "$w" || bad bare "the window didn't take 1000x700 at 100,100 (${WIDTH}x$HEIGHT at $X,$Y)"
    drag "$w" $((WIDTH / 2)) 12
    if dragged; then
      ok bare "dragging the top strip of a page with no drag markup moved the window from $x0,$y0 to $X,$Y$(pressed)"
    else
      bad bare "dragging the plain page's top strip left the window at $X,$Y (was $x0,$y0)"
    fi
    # Below the strip, the page's own: no move.
    x0=$X y0=$Y
    xdotool mousemove --window "$w" $((WIDTH / 2)) 200 mousedown 1 sleep 0.3 mousemove_relative 100 50 sleep 0.3 mouseup 1
    sleep 1
    eval "$(xdotool getwindowgeometry --shell "$w")"
    if [ "$X" = "$x0" ] && [ "$Y" = "$y0" ]; then
      ok bare "below the strip the page keeps its mouse"
    else
      bad bare "a drag in the page's body moved the window ($x0,$y0 -> $X,$Y)"
    fi
    xdotool mousemove --window "$w" $((WIDTH / 2)) 12 click --repeat 2 --delay 80 1
    if wait_for 10 maximized "$w"; then
      ok bare "a double-click on the strip maximized it (${WIDTH}x$HEIGHT)"
    else
      bad bare "after a double-click on the strip the window is ${WIDTH}x$HEIGHT"
    fi
  fi
  stop_app
  kill "$srv" 2>/dev/null || true
  start_app
}

claim_links() {
  local dir=$work/linked\ dir
  mkdir -p "$dir"
  local before; before=$(panes | wc -l)
  local enc; enc=$(python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.argv[1], safe=""))' "$dir")
  ARUGULA_STATE_DIR=$state "$app" "arugula://open?cwd=$enc" >>"$work/app.log" 2>&1 || true
  if ! wait_for 20 more_panes_than "$before"; then
    bad links "arugula://open?cwd=… made no pane"
    return
  fi
  local new; new=$(panes | tail -1)
  if wait_for 10 started_in "$dir"; then
    ok links "arugula://open?cwd=… opened %$new in $dir"
  else
    bad links "the new pane %$new didn't start in $dir: $(cat "$REC_DIR"/*/cwd | tr '\n' ' ')"
  fi
  if wait_for 15 shown_in "$dir"; then
    ok links "the window shows %$new ($(size_in "$dir"))"
  else
    bad links "the window didn't show %$new (size $(size_in "$dir"))"
  fi
  # A pane no window has shown yet, by link.
  local odir=$work/other
  mkdir -p "$odir"
  local other; other=$(il --json run --cwd "$odir" | python3 -c 'import json,sys; print(json.load(sys.stdin)["pane"])')
  wait_for 10 sized_in "$odir" || true
  sleep 1
  if shown_in "$odir"; then
    bad links "%$other was shown before its link ($(size_in "$odir")), so the link proves nothing"
  else
    ARUGULA_STATE_DIR=$state "$app" "arugula://pane/%25$other" >>"$work/app.log" 2>&1 || true
    if wait_for 15 shown_in "$odir"; then
      ok links "arugula://pane/%$other showed it ($(size_in "$odir"))"
    else
      bad links "arugula://pane/%$other didn't show it (size $(size_in "$odir"))"
    fi
  fi
  [ -n "$(window)" ] && [ "$(xdotool search --name '^Arugula$' | wc -l)" -eq 1 ] \
    || bad links "the links opened another window: $(xdotool search --name '^Arugula$' | wc -l)"
}

# The app as the packages install it: their .desktop file (from
# crates/desktop/linux/arugula.desktop, as tauri's bundler fills it in)
# claiming arugula://, and the Nautilus extension.
install_like_a_package() {
  local apps=$HOME/.local/share/applications bin=$work/bin
  mkdir -p "$apps" "$bin" "$HOME/.local/share/nautilus-python/extensions"
  printf '#!/bin/sh\nexec "%s" "$@"\n' "$app" >"$bin/arugula-desktop"
  chmod +x "$bin/arugula-desktop"
  sed -e '/{{[#/]if/d' -e "s|{{exec}}|$bin/arugula-desktop|g" -e 's|{{icon}}|arugula-desktop|' \
    -e 's|{{name}}|Arugula|' -e 's|{{categories}}|Development;|' -e 's|{{comment}}|Terminals|' \
    -e 's|{{mime_type}}|x-scheme-handler/arugula|' "$desktop_dir/linux/arugula.desktop" >"$apps/arugula.desktop"
  desktop-file-validate "$apps/arugula.desktop" || bad nautilus "the .desktop file doesn't validate"
  update-desktop-database "$apps"
  xdg-mime default arugula.desktop x-scheme-handler/arugula
  cp "$desktop_dir/linux/nautilus/arugula.py" "$HOME/.local/share/nautilus-python/extensions/"
}

nautilus_window() { xdotool search --onlyvisible --class '[Nn]autilus' >/dev/null 2>&1; }

# Right-click DIR's entry in Nautilus (shown in its parent, selected) or,
# with `background`, an empty spot inside DIR, with the mouse; then click
# *Open in Arugula* in the menu that opens.
nautilus_open() {
  local dir=$1 where=${2:-}
  # One window at a time: Nautilus is one process, whatever starts it.
  nautilus -q >/dev/null 2>&1 || true
  sleep 1
  if [ "$where" = background ]; then
    nautilus --new-window "$dir" >>"$work/nautilus.log" 2>&1 &
  else
    nautilus --new-window --select "$dir" >>"$work/nautilus.log" 2>&1 &
  fi
  pids+=($!)
  wait_for 60 nautilus_window || { echo "no Nautilus window: $(tail -3 "$work/nautilus.log")"; return 1; }
  sleep 3
  xdotool windowactivate --sync "$(xdotool search --onlyvisible --class '[Nn]autilus' | tail -1)"
  sleep 0.5
  local xy
  if [ "$where" = background ]; then
    xy=$("$here/click.py" --at --corner nautilus "Icon View" 10) || { echo "$xy"; return 1; }
  else
    xy=$("$here/click.py" --at nautilus "$(basename "$dir")" 10) || { echo "$xy"; return 1; }
  fi
  # shellcheck disable=SC2086 # "x y"
  xdotool mousemove $xy click 3
  sleep 1
  "$here/click.py" nautilus "Open in Arugula" 10
}

claim_nautilus() {
  install_like_a_package
  local dir=$work/projects/some\ project
  mkdir -p "$dir"
  local before; before=$(panes | wc -l)
  if ! out=$(nautilus_open "$dir" 2>&1); then
    bad nautilus "right-click > Open in Arugula: $out"
    return
  fi
  if wait_for 20 started_in "$dir"; then
    ok nautilus "right-click on a folder, $out: a new pane started in $dir"
  else
    bad nautilus "no pane started in $dir (panes $before -> $(panes | wc -l)): $(tail -5 "$work/app.log")"
  fi
  if wait_for 15 shown_in "$dir"; then
    ok nautilus "and the running app's window shows it ($(size_in "$dir"))"
  else
    bad nautilus "the window didn't show the new pane (size $(size_in "$dir"))"
  fi
  local inside=$work/projects/inside
  mkdir -p "$inside"
  if ! out=$(nautilus_open "$inside" background 2>&1); then
    bad nautilus "right-click inside a folder > Open in Arugula: $out"
  elif wait_for 20 started_in "$inside"; then
    ok nautilus "right-click inside a folder: a new pane started in $inside"
  else
    bad nautilus "no pane started in $inside"
  fi
  if [ "$(xdotool search --name '^Arugula$' | wc -l)" -eq 1 ]; then
    ok nautilus "one app, one window: the links went to the running app"
  else
    bad nautilus "$(xdotool search --name '^Arugula$' | wc -l) windows"
  fi
}

# How many times the app has said it took the global hotkey (settings.rs).
registered() { grep -c '^arugula: global hotkey ' "$work/app.log" || true; }
registered_since() { [ "$(registered)" -gt "$1" ]; }
claim_hotkey() {
  # Off: nothing happens.
  stop_app
  rm -f "$work/desktop.json"
  start_app
  local w; w=$(window)
  xdotool windowactivate --sync "$w"
  xdotool key ctrl+alt+space
  sleep 1.5
  if [ -n "$(window)" ]; then
    ok hotkey "off by default: Ctrl+Alt+Space left the window alone"
  else
    bad hotkey "with no settings Ctrl+Alt+Space hid the window"
  fi
  stop_app
  echo '{"hotkey_on": true}' >"$work/desktop.json"
  local before; before=$(registered)
  start_app
  # The window shows well before the app is done starting; it takes the
  # keys once it is, and says so (#295: a press before then made it open a
  # second window).
  wait_for 60 registered_since "$before" || bad hotkey "the app never said its hotkey was on: $(tail -3 "$work/app.log")"
  w=$(window)
  xdotool windowactivate --sync "$w"
  sleep 1.5
  xdotool key ctrl+alt+space
  if wait_for 15 no_window; then
    ok hotkey "on: Ctrl+Alt+Space hid the focused window"
  else
    bad hotkey "on: Ctrl+Alt+Space didn't hide the window"
  fi
  sleep 1
  xdotool key ctrl+alt+space
  if wait_for 15 has_window; then
    ok hotkey "and brought it back"
  else
    bad hotkey "a second Ctrl+Alt+Space didn't bring the window back"
  fi
}

# A wrong name fails here, before the app's slow start.
for c in "${claims[@]}"; do
  declare -F "claim_$c" >/dev/null || { echo "no claim $c (keys, titlebar, bare, links, hotkey, nautilus)" >&2; done_=1; exit 2; }
done
# The first launch on a first start opens on Your work, not the daemon's
# idle first pane (Arugula #2074).
launch_app
if wait_for 60 box "Your work"; then
  ok first-start "the first window shows Your work"
else
  bad first-start "the first window doesn't show Your work"
fi
stop_app
# The claims drive that pane: use it first, a line entered in it.
# (claim_keys empties what the recorder got before it types.)
il send --enter "%$(il --json ls | python3 -c 'import json, sys; print(json.load(sys.stdin)[0]["id"])')" used ||
  { echo "couldn't use the first pane" >&2; exit 1; }
start_app
for c in "${claims[@]}"; do
  "claim_$c"
done
done_=1
if [ -n "${KEEP:-}" ]; then
  echo "KEEP: DISPLAY=$DISPLAY state=$state work=$work"
  echo "$work" >/tmp/app-work
  sleep infinity
fi
exit $failed
