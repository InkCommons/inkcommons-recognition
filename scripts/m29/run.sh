#!/usr/bin/env bash
# M2.9 on GEEKR9 (ml/recipes/m2.9.toml). Started with setsid from
# ~/inkcommons-m29/repo inside the nix shell named in env.sh, after
# ../watch.sh. At most 10 threads, nice -n 19: nine single-threaded
# training processes (3 seeds x 3 arms), then at most 8 single-threaded
# inkrec workers. Writes ../pids, ../platform.log, ../progress.log and
# ../done.
source ../env.sh
top=$(cd .. && pwd)
trap 'touch "$top/done"' EXIT
g=data/generated m=models/m29 base=models/m28
{
  echo "pgid $(ps -o pgid= $$ | tr -d ' ')"
  echo "run $$"
} >> "$top/pids"
# Option 2: start only with MemAvailable >= 12 GiB, and with the memory
# pressure the watcher needs.
start_kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
echo "start MemAvailable $start_kib KiB, $(grep full /proc/pressure/memory) $(date -u)" >> "$top/progress.log"
(( start_kib >= 12 * 1024 * 1024 )) || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
[ -r /proc/pressure/memory ] || { echo "no PSI: the watcher cannot pause on pressure" >&2; exit 1; }
(cd "$top" && sha256sum --quiet -c inputs.sha256)
# No private data on this host: the only ink is synthetic (data/generated)
# or the committed fixtures, and no input path names a private directory.
! find . -path ./.julia -prune -o -name "*.inkml" -print | grep -v -e "^./data/generated/" -e "^./eval/fixtures/" | grep -q . ||
  { echo "unexpected ink outside data/generated" >&2; exit 1; }
! grep -q -e private -e captures "$top/inputs.sha256" || { echo "private input listed" >&2; exit 1; }
{
  date -u; git rev-parse HEAD; grep -m1 'model name' /proc/cpuinfo
  julia --version; rustc -V; cargo -V
} > "$top/platform.log"
nice -n 19 cargo build --quiet --locked --release -j4 -p inkcommons-eval -p inkcommons-preprocess-ffi
nice -n 19 julia -t1,0 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
sha256sum ml/Manifest.toml target/release/inkrec target/release/libinkcommons_preprocess_ffi.so >> "$top/platform.log"
available() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
wait_memory() { while (( $(available) < 9000000 )); do sleep 15; done; }
mkdir -p "$m/logs"
jobs=()
for seed in 7 17 27; do
  for arm in control delayed start; do
    wait_memory
    nice -n 19 julia -t1,0 --gcthreads=1 --project=ml ml/scripts/m29.jl \
      "$g/m24c/tablet" "$g/m28/robust" "$g/m29/robust" "$g/m27b/numeric" "$g/m29/numeric" \
      "$g/m26b/special" "$g/m29/special" "$g/plucoll" "$g/m24c/nluk.txt" data/texts.toml \
      "$base" "$m" "$seed" "$arm" > "$m/logs/$seed-$arm.log" 2>&1 &
    jobs+=("$!")
    echo "julia $! $seed $arm" >> "$top/pids"
    sleep 60
  done
done
status=0
for job in "${jobs[@]}"; do wait "$job" || status=1; done
echo "trained $(date -u) status $status" >> "$top/progress.log"
[ "$status" = 0 ]
pairs() {
  for seed in 7 17 27; do
    echo "baseline/$seed=$base/$seed/robust/model.safetensors"
    for arm in control delayed start; do echo "$arm/$seed=$m/$seed/$arm/model.safetensors"; done
  done
}
mapfile -t models < <(pairs)
score() {
  nice -n 19 scripts/m29-score.sh "$1" "$m/scores-$1" 8 models/m24c/lm "$g/m24c/tablet" \
    "$g/m26b/special" "$g/plucoll" "$g/m28/numeric-eval" "$g/m28" "$g/m29" "${models[@]}"
}
score valid > "$m/logs/score-valid.log" 2>&1
echo "valid scored $(date -u)" >> "$top/progress.log"
# The choice is frozen before any test ink is read.
nice -n 19 julia -t1,0 --project=ml ml/scripts/m29_select.jl "$m/scores-valid" "$m/choice.json" \
  > "$m/logs/select.log" 2>&1
cat "$m/logs/select.log" >> "$top/progress.log"
score test > "$m/logs/score-test.log" 2>&1
(cd "$m" && find . -type f ! -name outputs.sha256 -print0 | sort -z | xargs -0 sha256sum) > "$m/outputs.sha256"
echo "finished $(date -u)" >> "$top/progress.log"
