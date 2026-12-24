#!/usr/bin/env bash
# M2.10 remote run (eval/thresholds/m2.10-real.toml). Started with setsid
# from <workdir>/repo after ../watch.sh. Writes ../pids first, then
# ../platform.log, ../progress.log, ../outputs.sha256 and ../done.
#
# 1. Builds inksynth, inkrec and the preprocessing library (cargo -j4).
# 2. Generates the synthetic replay and guard corpora from committed
#    configs: data/synth/m29/robust.toml and numeric.toml (the M2.9 twins)
#    and data/synth/m210/long-numbers.toml.
# 3. Fine-tunes the M2.9 preview (../base) for the 12 jobs of ../jobs.tsv
#    (arms f00, r05, r15, r30 x seeds 7, 17, 27) with
#    ml/scripts/writer_finetune.jl: 6 epochs, rate 5e-4, batch 32, every
#    epoch kept. The real ink is ../writer (the maintainer's own captures
#    routed to training, staged for this run only); f00 has none.
# 4. Scores the synthetic guard (greedy, `strokes` mark order): the base
#    and every final checkpoint on the valid splits of the three corpora.
# At most 5 trainers at once (one Julia, one BLAS and one GC thread each),
# under nice -n 19. Resumable: finished jobs and scores are skipped. The
# held-out line dev and test never come here.
top=$(cd .. && pwd)
rm -f "$top/done"
trap 'touch "$top/done"' EXIT
{
  echo "pgid $(ps -o pgid= $$ | tr -d ' ')"
  echo "run $$"
} >> "$top/pids"
source scripts/m210/env.sh
JULIA=$(command -v julia) CARGO=$(command -v cargo)
set +e
log() { echo "$* $(date -u)" >> "$top/progress.log"; }
start_kib=$(awk '/MemAvailable/ { print $2 }' /proc/meminfo)
log "start MemAvailable $start_kib KiB"
(( start_kib >= 12 * 1024 * 1024 )) || { echo "MemAvailable below 12 GiB, not starting" >&2; exit 1; }
(cd "$top" && sha256sum --quiet -c inputs.sha256) || { echo "input hash mismatch, not starting" >&2; exit 1; }
# Ink only in the staged writer directory, the staged PluColl corpus and
# the corpora generated here; never a held-out line capture.
unexpected=$(comm -23 <(find . -path ./data/generated -prune -o -path ./.git -prune -o \
    \( -name '*.inkml' -o -name '*.zip' \) -print | sed 's|^\./||' | sort) <(git ls-files '*.inkml' '*.zip' | sort) | head -1
  find "$top" -maxdepth 1 \( -name '*.inkml' -o -name '*.zip' \))
[ -z "$unexpected" ] || { echo "unexpected ink or archive staged: $unexpected" >&2; exit 1; }
! grep -rqs -e 'inkcommons-line-heldout' "$top/writer" || { echo "held-out ink staged, not starting" >&2; exit 1; }
{
  date -u; cat "$top/COMMIT"; grep -m1 "model name" /proc/cpuinfo; nproc; "$JULIA" --version; "$CARGO" --version
} > "$top/platform.log"
nice -n 19 "$CARGO" build --locked --release -j4 -p inkcommons-synth -p inkcommons-eval -p inkcommons-preprocess-ffi \
  >> "$top/build.log" 2>&1 || { echo "build failed" >&2; exit 1; }
export INKCOMMONS_PREPROCESS_LIB=$PWD/target/release/libinkcommons_preprocess_ffi.so
synth=target/release/inksynth inkrec=target/release/inkrec
export OPENBLAS_NUM_THREADS=1
nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --project=ml -e 'using Pkg; Pkg.instantiate(); Pkg.precompile()'
sha256sum ml/Manifest.toml >> "$top/platform.log"
g=data/generated
nluk=$g/m24c/nluk.txt
gen() { # name config texts
  [ -e "$g/$1/manifest.json" ] && return 0
  rm -rf "$g/$1"
  nice -n 19 "$synth" --config "$2" --texts "$3" --exclude-nluk-tokens "$nluk" --out "$g/$1" >> "$top/generate.log" 2>&1
}
gen m29/robust data/synth/m29/robust.toml data/texts.toml || { echo "robust failed" >&2; exit 1; }
gen m29/numeric data/synth/m29/numeric.toml data/texts-numeric.toml || { echo "numeric failed" >&2; exit 1; }
gen m210/long-numbers data/synth/m210/long-numbers.toml data/texts-long-numbers.toml || { echo "long failed" >&2; exit 1; }
for c in m29/robust m29/numeric m210/long-numbers plucoll; do sha256sum "$g/$c/manifest.json"; done >> "$top/platform.log"
log "corpora ready"

available() { awk '/MemAvailable/ { print $2 }' /proc/meminfo; }
wait_memory() { while (( $(available) < 9000000 )); do sleep 15; done; }
w=models/m2.10
status=0
mkdir -p "$w"
running=()
while IFS=$'\t' read -r arm seed copies sfr sen nfr nen efr een real; do
  [[ $arm == \#* ]] && continue
  out=$w/$arm/$seed
  [ -e "$out/model.safetensors" ] && { log "skipped $arm $seed (trained)"; continue; }
  rm -rf "$out"; mkdir -p "$(dirname "$out")"
  if (( ${#running[@]} >= 5 )); then wait "${running[0]}" || status=1; running=("${running[@]:1}"); fi
  wait_memory
  ink=(); [ "$copies" != - ] && ink=(--writer "$top/writer" --writer-ink own --copies "$copies")
  nice -n 19 "$JULIA" -t1,0 --gcthreads=1 --startup-file=no --heap-size-hint=3G --project=ml \
    ml/scripts/writer_finetune.jl --base "$top/base" --out "$out" --seed "$seed" "${ink[@]}" \
    --synth "$g/m29/robust" --synth-fr "$sfr" --synth-en "$sen" \
    --numeric "$g/m29/numeric" --numeric-fr "$nfr" --numeric-en "$nen" \
    --extra "$g/m210/long-numbers" --extra-fr "$efr" --extra-en "$een" \
    --real "$g/plucoll" --real-count "$real" \
    --epochs 6 --rate 0.0005 --batch-size 32 --keep-epochs 1 > "$out.log" 2>&1 < /dev/null &
  running+=("$!")
  echo "julia $! $arm $seed" >> "$top/pids"
  log "started $arm $seed"
  sleep 20
done < "$top/jobs.tsv"
for p in "${running[@]}"; do wait "$p" || status=1; done
log "training finished status $status"

# Synthetic guard: greedy CER on the valid splits, base and final models.
score() { # name model corpus
  local dir=scores/$1/$3
  [ -e "$dir/cer.tsv" ] && return 0
  rm -rf "$dir"; mkdir -p "$(dirname "$dir")"
  nice -n 19 "$inkrec" batch "$2" "$g/$3" valid "$dir" --mark-order strokes > /dev/null 2>&1 || return 1
  for lang in fr en; do
    "$inkrec" score "$dir/$lang/refs.tsv" "$dir/$lang/hyps.tsv" |
      awk -F'\t' -v l="$lang" '$2 == "strict" { print l "\t" $5 "\t" $6 }'
  done > "$dir/cer.tsv"
}
export -f score; export g inkrec
{
  for c in m29/robust m29/numeric m210/long-numbers; do
    echo "base $top/base/model.safetensors $c"
    for m in "$w"/*/*/model.safetensors; do
      n=${m#"$w"/}; n=${n%/model.safetensors}; echo "${n/\//-} $m $c"
    done
  done
} | xargs -P 8 -L 1 bash -c 'score "$@"' _ || status=1
log "guard scored status $status"
(cd "$w" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$top/outputs.sha256"
log "finished status $status"
[ "$status" = 0 ]
