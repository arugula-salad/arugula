#!/bin/bash
# Checks a built Arugula.app's Info.plist for what Arugula-Info.plist and
# Arugula-Debug-Info.plist merge into it, where iOS reads it: the top level.
# UIBackgroundModes once sat inside the URL type's dict, where iOS ignores it,
# so quiet pushes (Arugula #1432) never woke the app (Arugula #2181). The
# chief of staff's call (Arugula #2177) needs audio there too, and the
# microphone's purpose, or iOS ends the app when it asks for the mic. Not
# voip: it's for PushKit's pushes, and App Review refuses it without them.
#   native/ios/check-info.sh APP
set -euo pipefail
app=${1:?usage: check-info.sh APP}
plist="$app/Info.plist"
[ -f "$plist" ] || { echo "check-info.sh: no $plist" >&2; exit 1; }
fail() { echo "check-info.sh: $plist: $1" >&2; exit 1; }
modes=$(/usr/libexec/PlistBuddy -c 'Print :UIBackgroundModes' "$plist" 2>/dev/null) \
  || fail "no UIBackgroundModes at the top level"
for mode in remote-notification audio; do
  grep -qx "[[:space:]]*$mode" <<<"$modes" || fail "UIBackgroundModes hasn't $mode"
done
grep -qx '[[:space:]]*voip' <<<"$modes" && fail "UIBackgroundModes has voip, which needs PushKit"
/usr/libexec/PlistBuddy -c 'Print :NSMicrophoneUsageDescription' "$plist" >/dev/null 2>&1 \
  || fail "no NSMicrophoneUsageDescription"
schemes=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleURLTypes:0:CFBundleURLSchemes' "$plist" 2>/dev/null) \
  || fail "no CFBundleURLTypes with URL schemes"
grep -qx '[[:space:]]*arugula' <<<"$schemes" \
  || fail "CFBundleURLTypes hasn't the arugula scheme"
echo "check-info.sh: $app: background modes, the microphone's purpose and arugula:// in place"
