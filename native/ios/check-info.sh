#!/bin/bash
# Checks a built Arugula.app's Info.plist for what Arugula-Info.plist and
# Arugula-Debug-Info.plist merge into it, where iOS reads it: the top level.
# UIBackgroundModes once sat inside the URL type's dict, where iOS ignores it,
# so quiet pushes (Arugula #1432) never woke the app (Arugula #2181). The
# chief of staff's call (Arugula #2177) needs audio there too, and the
# microphone's purpose, or iOS ends the app when it asks for the mic. Not
# voip: it's for PushKit's pushes, and App Review refuses it without them.
# App Store Connect also refuses a build whose code, an SDK's included, calls
# an API behind a permission its Info.plist has no purpose for: LiveKit's
# WebRTC links the camera's, so build 6 failed processing (Arugula #2249).
# So each Mach-O in the app is checked for those APIs' classes, and each one
# found needs its key.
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
# CLASSES KEY: an API's classes (nm's _OBJC_CLASS_$_NAME) and the purpose it needs.
purposes='AVCaptureDevice|AVCaptureSession NSCameraUsageDescription
CBCentralManager|CBPeripheralManager NSBluetoothAlwaysUsageDescription
CLLocationManager NSLocationWhenInUseUsageDescription
PHPhotoLibrary NSPhotoLibraryUsageDescription
CNContactStore NSContactsUsageDescription
EKEventStore NSCalendarsUsageDescription
SFSpeechRecognizer NSSpeechRecognitionUsageDescription
CMMotionManager NSMotionUsageDescription
MPMediaLibrary NSAppleMusicUsageDescription
NFCNDEFReaderSession|NFCTagReaderSession NFCReaderUsageDescription
ATTrackingManager NSUserTrackingUsageDescription'
# The app's executable, its debug dylib and its frameworks' binaries.
# nm fails on what isn't a Mach-O (a script); the check below catches none read.
imports=$({ find "$app" -type f \( -perm -u+x -o -name '*.dylib' \) -exec nm -u {} + 2>/dev/null || true; } \
  | sed -n 's/^_OBJC_CLASS_\$_//p' | sort -u)
[ -n "$imports" ] || fail "no Objective-C classes imported, so nm read no binary"
while read -r classes key; do
  used=$(grep -xE "$classes" <<<"$imports" | head -1) || continue
  /usr/libexec/PlistBuddy -c "Print :$key" "$plist" >/dev/null 2>&1 \
    || fail "no $key, which $used (linked in the app) needs"
done <<<"$purposes"
schemes=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleURLTypes:0:CFBundleURLSchemes' "$plist" 2>/dev/null) \
  || fail "no CFBundleURLTypes with URL schemes"
grep -qx '[[:space:]]*arugula' <<<"$schemes" \
  || fail "CFBundleURLTypes hasn't the arugula scheme"
echo "check-info.sh: $app: background modes, the purposes its APIs need and arugula:// in place"
