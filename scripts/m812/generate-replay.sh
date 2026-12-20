#!/usr/bin/env bash
# M8.12: regenerate M8.11d's old-layout synthetic features
# (math-realism-v1-pairs, manifest 9c5867ad..., the [replay] of
# eval/thresholds/m8.12.toml) on HOST, a host that receives synthetic data
# only (GEEKR9). Use it only if no copy with that manifest hash is left.
# The stage is `git archive 9728689` (#178, M8.11: engine pinned at
# d594bb49, the commit whose binaries made the corpus), ink and archive
# files removed. The remote work builds with THREADS jobs (default 4, at
# most 10) under nice 19, waits for 12 GiB available and pauses below 6 GiB,
# then runs, as docs/datasets/inkcommons-synthetic-math.md and
# scripts/m8.11.sh did:
#   inksynth math --config data/synth/math-realism.toml --out data/generated/math-realism-v1
#   inkrec math-pairs data/generated/math-realism-v1 data/generated/math-realism-v1-pairs
# and checks the corpus manifest (e9d555f1...) and the feature manifest
# (9c5867ad...). Fetch and delete with
#   scripts/m812/generate-replay.sh --fetch HOST LOCAL
# Usage: scripts/m812/generate-replay.sh HOST [THREADS]
set -euo pipefail
commit=9728689
corpus_prefix=e9d555f1
features_sha=9c5867ad6b2e50b6ea9160e0af5d96d6329a5254c9c2c8672c018eecdda35e08
work=inkcommons-m812-replay
here=$(cd "$(dirname "$0")/../.." && pwd)
if [ "${1:-}" = --fetch ]; then
  [ $# = 3 ] || { sed -n 2,18p "$0" >&2; exit 2; }
  host=$2 local=$3
  [ "$(ssh -o BatchMode=yes "$host" "cat ~/$work/status 2>/dev/null")" = ok ] || { echo "not finished on $host" >&2; exit 1; }
  mkdir -p "$local"
  rsync -a "$host:$work/repo/data/generated/math-realism-v1-pairs" "$local/"
  [ "$(sha256sum "$local/math-realism-v1-pairs/manifest.json" | cut -d' ' -f1)" = "$features_sha" ] ||
    { echo "feature manifest differs from 9c5867ad..." >&2; exit 1; }
  ssh -o BatchMode=yes "$host" "cat ~/$work/outputs.sha256" > "$local/math-realism-v1-pairs.outputs.sha256"
  (cd "$local" && sha256sum --quiet -c math-realism-v1-pairs.outputs.sha256) || { echo "hash mismatch" >&2; exit 1; }
  ssh -o BatchMode=yes "$host" "cat ~/$work/watch.log 2>/dev/null; chmod -R u+w ~/$work && rm -rf ~/$work
    test ! -e ~/$work && echo 'remote work directory deleted'"
  exit 0
fi
[ $# -ge 1 ] || { sed -n 2,18p "$0" >&2; exit 2; }
host=$1 threads=${2:-4}
case $threads in [1-9]|10) ;; *) echo "THREADS must be 1..10" >&2; exit 2 ;; esac
git -C "$here" cat-file -e "$commit^{commit}" || { echo "commit $commit missing: fetch first" >&2; exit 1; }
ssh -o BatchMode=yes "$host" "test ! -e ~/$work" || { echo "~/$work exists on $host" >&2; exit 1; }
git -C "$here" archive "$commit" | ssh -o BatchMode=yes "$host" \
  "mkdir -p ~/$work/repo && tar -x -C ~/$work/repo && find ~/$work/repo \( -name '*.inkml' -o -name '*.zip' \) -delete && echo $commit > ~/$work/COMMIT"
# The remote script is sent on stdin: the archived commit predates it.
ssh -o BatchMode=yes "$host" "cat > ~/$work/remote.sh" <<REMOTE
#!/usr/bin/env bash
set -euo pipefail
cd ~/$work/repo
avail() { awk '/MemAvailable/ { print \$2 }' /proc/meminfo; }
echo \$\$ > ../pid
until (( \$(avail) >= 12 * 1024 * 1024 )); do sleep 30; done
pgid=\$(ps -o pgid= \$\$ | tr -d ' ')
(
  while [ ! -e ../done ]; do
    if (( \$(avail) < 6 * 1024 * 1024 )); then
      kill -STOP -- "-\$pgid"; echo "paused \$(date -u +%FT%TZ)" >> ../watch.log
      until (( \$(avail) > 8 * 1024 * 1024 )); do sleep 10; done
      kill -CONT -- "-\$pgid"; echo "resumed \$(date -u +%FT%TZ)" >> ../watch.log
    fi
    sleep 10
  done
) &
trap 'touch ../done' EXIT
export CARGO_HOME=\$PWD/../cargo CARGO_TARGET_DIR=\$PWD/../target CARGO_BUILD_JOBS=$threads
nix --extra-experimental-features 'nix-command flakes' shell nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc -c \\
  nice -n 19 cargo build --release --locked -p inkcommons-synth -p inkcommons-eval
nice -n 19 ../target/release/inksynth math --config data/synth/math-realism.toml --out data/generated/math-realism-v1
sha256sum data/generated/math-realism-v1/manifest.json | grep -q '^$corpus_prefix' ||
  { echo "corpus manifest differs from $corpus_prefix..." > ../status; exit 1; }
nice -n 19 ../target/release/inkrec math-pairs data/generated/math-realism-v1 data/generated/math-realism-v1-pairs
sha256sum data/generated/math-realism-v1-pairs/manifest.json | grep -q '^$features_sha' ||
  { echo "feature manifest differs from 9c5867ad..." > ../status; exit 1; }
(cd data/generated && find math-realism-v1-pairs -type f -print0 | sort -z | xargs -0 sha256sum) > ../outputs.sha256
echo ok > ../status
REMOTE
ssh -o BatchMode=yes "$host" "cd ~/$work && setsid nohup bash remote.sh > run.log 2>&1 < /dev/null &"
echo "started on $host at $commit; poll: ssh $host cat ~/$work/status ~/$work/run.log"
echo "then: scripts/m812/generate-replay.sh --fetch $host LOCAL"
