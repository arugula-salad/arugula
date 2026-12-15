#!/usr/bin/env bash
# `scripts/release check-openvsx` (#2136): after the publish, a warning and
# a line in the job's summary when Open VSX doesn't serve the editor
# extension's version, since chant's own warning is lost in its log. A fake
# curl answers for Open VSX, so nothing reaches the network.
#
#   scripts/tests/release-openvsx.sh
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
bad() { printf 'FAIL  %s\n' "$*"; fail=1; }
ok() { printf 'ok    %s\n' "$*"; }

# The fake Open VSX: $FAKE/status is what it answers each request, and each
# URL asked is logged in $FAKE/urls.
mkdir "$tmp/bin"
cat >"$tmp/bin/curl" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "${!#}" >>"$FAKE/urls"
cat "$FAKE/status"
EOF
chmod +x "$tmp/bin/curl"
export FAKE=$tmp PATH="$tmp/bin:$PATH" ARUGULA_OPENVSX_URL=https://ovsx.test ARUGULA_OPENVSX_WAIT=0 GITHUB_STEP_SUMMARY=$tmp/summary

ext=$root/crates/arugulad-editor/src/editor/ext/package.json
v=$(jq -r .version "$ext")
want="https://ovsx.test/api/$(jq -r .publisher "$ext")/$(jq -r .name "$ext")/$v"

check() { (cd "$root" && scripts/release check-openvsx) >"$tmp/out" 2>&1; }

: >"$tmp/urls"; echo 200 >"$tmp/status"
if check && grep -q "Open VSX has .*@$v" "$tmp/out"; then ok "passes when Open VSX serves $v"; else bad "fails when Open VSX serves $v: $(cat "$tmp/out")"; fi
if [ "$(cat "$tmp/urls")" = "$want" ]; then ok "asks once, for $want"; else bad "asked for: $(cat "$tmp/urls")"; fi
if [ -s "$tmp/summary" ]; then bad "a summary line when Open VSX serves $v: $(cat "$tmp/summary")"; else ok "no summary line when Open VSX serves $v"; fi

: >"$tmp/urls"; echo 404 >"$tmp/status"
# A warning for now, not a failure, while Open VSX refuses every upload.
if check; then ok "warns, not fails, when Open VSX hasn't got $v"; else bad "fails when Open VSX hasn't got $v"; fi
if grep -q "::warning::Open VSX doesn't have .*@$v (it answered 404" "$tmp/out"; then ok "says so, with what Open VSX answered"; else bad "says: $(cat "$tmp/out")"; fi
if grep -q "Open VSX doesn't have .*@$v" "$tmp/summary"; then ok "names the missing version in the job's summary"; else bad "summary: $(cat "$tmp/summary" 2>/dev/null)"; fi
tries=$(wc -l <"$tmp/urls" | tr -d ' ')
if [ "$tries" = 3 ]; then ok "tries three times first"; else bad "tried $tries times"; fi

exit "$fail"
