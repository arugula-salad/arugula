#!/usr/bin/env bash
# `scripts/release cut` (#2224): the cut passes only when origin's
# chant/lifecycle lists the tag's release, as the publish fetches and reads
# it. A stub chant stands in: its cut records the release on the local
# chant/lifecycle and pushes it, and loses the push race to another writer
# as many times as $stub/races says, warning and exiting 0 as chant does.
# Against a local bare repository standing in for GitHub, so nothing reaches
# the network.
#
#   scripts/tests/release-cut.sh
set -euo pipefail

release=$(cd "$(dirname "$0")/.." && pwd)/release
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
bad() { printf 'FAIL  %s\n' "$*"; fail=1; }

export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid
unset ARUGULA_RELEASE_SKIP_GREEN GITHUB_ACTIONS
stub=$tmp/stub
mkdir -p "$stub"
export STUB=$stub CHANT=$stub/chant
cat >"$CHANT" <<'SH'
#!/usr/bin/env bash
# release cut TAG ... | release list --json, on the chant/lifecycle of the
# repository this runs in.
set -euo pipefail
echo "$*" >>"$STUB/calls"
# Run from the member's directory, as chant is; its paths are the branch's.
cd "$(git rev-parse --show-toplevel)"
case "$1 $2" in
  "release cut")
    [ ! -f "$STUB/refuse" ] || { echo "error: not green [release-not-green]" >&2; exit 1; }
    tip=$(git rev-parse -q --verify chant/lifecycle || true)
    blob=$(echo "{\"label\":\"$3\"}" | git hash-object -w --stdin)
    idx=$(mktemp)
    if [ -n "$tip" ]; then GIT_INDEX_FILE=$idx git read-tree "$tip"; fi
    GIT_INDEX_FILE=$idx git update-index --add --cacheinfo "100644,$blob,releases/$3.json"
    tree=$(GIT_INDEX_FILE=$idx git write-tree)
    rm -f "$idx"
    commit=$(git commit-tree "$tree" ${tip:+-p "$tip"} -m "Release $3")
    git update-ref refs/heads/chant/lifecycle "$commit"
    races=$(cat "$STUB/races" 2>/dev/null || echo 0)
    if [ "$races" -gt 0 ]; then
      echo $((races - 1)) >"$STUB/races"
      # CI's commit records, pushed first.
      (cd "$STUB/other" && git fetch -q origin +chant/lifecycle:chant/lifecycle &&
        git commit-tree "$(git rev-parse 'chant/lifecycle^{tree}')" -p chant/lifecycle -m "ci: 1 commit record" |
        xargs -I{} git push -q origin {}:refs/heads/chant/lifecycle)
    fi
    echo "Cut $3"
    git push -q origin chant/lifecycle 2>/dev/null ||
      echo "warning: chant/lifecycle remote branch has moved since this run started" >&2
    ;;
  "release list")
    printf '{"releases":['
    sep=''
    for f in $(git ls-tree --name-only chant/lifecycle releases/ 2>/dev/null); do
      f=${f#releases/}
      printf '%s{"label":"%s"}' "$sep" "${f%.json}"; sep=,
    done
    printf ']}\n'
    ;;
  *) exit 2 ;;
esac
SH
chmod +x "$CHANT"

git init -q --bare "$tmp/origin.git"
git init -q "$tmp/work"
cd "$tmp/work"
mkdir -p release/app release/daemon
touch release/app/.keep release/daemon/.keep
git add release
git commit -q -m one
git remote add origin "$tmp/origin.git"
git push -q origin HEAD:refs/heads/main
git commit-tree "$(git mktree </dev/null)" -m lifecycle | xargs -I{} git push -q origin {}:refs/heads/chant/lifecycle
git clone -q "$tmp/origin.git" "$stub/other"

n=0
expect() { # WANT RACES TAG [ENV...]: `release cut TAG`'s exit status is WANT when its push loses RACES times
  local want=$1 got=0
  echo "$2" >"$stub/races"
  shift 2
  n=$((n + 1))
  git tag -a "$1" -m "$1" HEAD
  git fetch -q origin +chant/lifecycle:chant/lifecycle
  : >"$stub/calls"
  env "${@:2}" "$release" cut "$1" >"$tmp/out" 2>&1 || got=$?
  if [ "$got" = "$want" ]; then printf 'ok    cut %s %s: %s\n' "$1" "$(wc -l <"$stub/calls" | tr -d ' ') call(s)" "$(tail -1 "$tmp/out")"
  else bad "cut $1: exit $got, wanted $want: $(cat "$tmp/out")"; fi
}
on_origin() { # TAG: origin's chant/lifecycle has TAG's release
  git ls-tree --name-only "$(git ls-remote "$tmp/origin.git" refs/heads/chant/lifecycle | cut -f1)" releases/ 2>/dev/null | grep -qx "releases/$1.json"
}

# Its push lands: one cut.
expect 0 0 app-v1.0.0
on_origin app-v1.0.0 || bad "app-v1.0.0 isn't on origin"
grep -q "^release cut app-v1.0.0 --at $(git rev-parse HEAD) --lane app --yes$" "$stub/calls" || bad "app-v1.0.0's cut: $(cat "$stub/calls")"

# app-v0.33.3's case: the push loses once, the record isn't on origin, and
# it's cut again on origin's tip.
expect 0 1 app-v1.0.1
on_origin app-v1.0.1 || bad "app-v1.0.1 isn't on origin after a lost race"
[ "$(grep -c '^release cut' "$stub/calls")" = 2 ] || bad "app-v1.0.1: wanted 2 cuts: $(cat "$stub/calls")"
grep -q "warning: origin's chant/lifecycle has no release labelled app-v1.0.1 after cut 1 of 3" "$tmp/out" || bad "app-v1.0.1 doesn't say why it cut again: $(cat "$tmp/out")"

# Lost every time: the cut fails, before anything is built.
expect 1 3 app-v1.0.2
on_origin app-v1.0.2 && bad "app-v1.0.2 is on origin"
grep -q "release-not-found: re-run this job" "$tmp/out" || bad "app-v1.0.2 doesn't say what failed: $(cat "$tmp/out")"

# The daemon's lane, under the override.
expect 0 0 v1.0.0 ARUGULA_RELEASE_SKIP_GREEN=1
grep -q -- "--lane daemon --override-green --yes$" "$stub/calls" || bad "v1.0.0's cut: $(cat "$stub/calls")"

# A refused cut stops at chant's exit, and isn't tried again.
touch "$stub/refuse"
expect 1 0 v1.0.1
[ "$(wc -l <"$stub/calls" | tr -d ' ')" = 1 ] || bad "v1.0.1 was tried again: $(cat "$stub/calls")"
rm "$stub/refuse"

[ "$fail" = 0 ] && echo "release cut: all passed"
exit "$fail"
