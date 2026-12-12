#!/usr/bin/env bash
# Tests `scripts/native-notices check` (Arugula #2193) on a copy of the
# notices and what they're made from: current, it passes; when native/core's
# Cargo.lock, Package.resolved or Android's dependencies change, it names
# the stale files and fails; an Android change outside `dependencies` isn't
# one.
#
#   scripts/tests/native-notices.sh
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0
bad() { printf 'FAIL  %s\n' "$*"; fail=1; }

tree=$work/tree
resolved=native/ios/Arugula.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved
reset() {
  rm -rf "$tree"
  mkdir -p "$tree"
  (cd "$root" && for f in scripts/native-notices native/core/Cargo.toml native/core/Cargo.lock native/core/about.toml \
    native/ios/build.sh native/ios/Arugula/Notices native/android/build.gradle.kts native/android/settings.gradle.kts \
    native/android/core/build.gradle.kts native/android/app/build.gradle.kts native/android/app/src/main/assets/notices "$resolved"; do
    [ -e "$f" ] || continue
    mkdir -p "$tree/$(dirname "$f")"
    cp -R "$f" "$tree/$f"
  done)
}
check() { "$tree/scripts/native-notices" check >"$work/out" 2>&1; }

reset
check || bad "current: check failed: $(cat "$work/out")"

reset
echo '# a new crate' >>"$tree/native/core/Cargo.lock"
if check; then bad "Cargo.lock changed: check passed"; fi
grep -q 'native/ios/Arugula/Notices/notices-core.txt' "$work/out" || bad "Cargo.lock: the iPhone's core notices not named: $(cat "$work/out")"
grep -q 'assets/notices/notices-core.txt' "$work/out" || bad "Cargo.lock: Android's core notices not named"
if grep -q 'notices-gradle' "$work/out"; then bad "Cargo.lock: the Gradle notices named"; fi

reset
mkdir -p "$tree/$(dirname "$resolved")"
echo '{"pins": [], "version": 3, "changed": true}' >"$tree/$resolved"
if check; then bad "Package.resolved changed: check passed"; fi
grep -q 'notices-swift.txt' "$work/out" || bad "Package.resolved: the Swift notices not named: $(cat "$work/out")"

reset
sed -i.bak 's|^dependencies {|dependencies {\n    implementation("com.squareup.okhttp3:okhttp:5.0.0")|' "$tree/native/android/app/build.gradle.kts"
if check; then bad "an Android dependency added: check passed"; fi
grep -q 'notices-gradle.txt' "$work/out" || bad "Android dependency: the Gradle notices not named: $(cat "$work/out")"

reset
sed -i.bak 's|versionName = "|versionName = "9|' "$tree/native/android/app/build.gradle.kts"
check || bad "Android's versionName changed: check failed: $(cat "$work/out")"

[ "$fail" = 0 ] && echo "native-notices: ok"
exit "$fail"
