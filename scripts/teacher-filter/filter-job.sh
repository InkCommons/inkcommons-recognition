#!/bin/sh
# #388 phase 2: read every rendered train and valid line of a documents
# corpus with M2.9, then with the teacher the lines M2.9 fails plus a seeded
# audit sample (ADR 0051 and its Amendment 1), and filter. Run inside a
# memory-capped scope from a directory holding models/ (the pinned teacher
# GGUF files), src/ (this repository) and the corpus. Never reads test.
# Resumes interrupted readings.
# usage: CORPUS=out/documents-v1 INKREC=target/release/inkrec M29=in/m2.9-preview/model.safetensors OUT=out/filter \
#   [TRAIN_AUDIT=0.1] [VALID_AUDIT=1] [AUDIT_SEED=388] sh filter-job.sh
set -eu
mkdir -p "$OUT"
script=src/ml/scripts/teacher_filter.jl
project="${JULIA_PROJECT:-src/ml}"
seed="${AUDIT_SEED:-388}"
audit() { if [ "$1" = train ]; then echo "${TRAIN_AUDIT:-0.1}"; else echo "${VALID_AUDIT:-1}"; fi; }
for split in valid train; do
  julia --project="$project" "$script" read-m29 "$INKREC" "$M29" "$CORPUS" "$split" "$OUT/m29-$split.jsonl"
  julia --project="$project" "$script" plan "$CORPUS" "$split" "$OUT/m29-$split.jsonl" "$(audit $split)" "$seed"
done
# One slot, a 2,048-token context and no prompt cache in RAM: about 3 GB.
llama-server -m models/Qwen3VL-4B-Instruct-Q4_K_M.gguf \
  --mmproj models/mmproj-Qwen3VL-4B-Instruct-Q8_0.gguf \
  -t 8 -np 1 -c 2048 --cache-ram 0 -fa on -ctk q8_0 -ctv q8_0 \
  --host 127.0.0.1 --port 18732 --no-webui > "$OUT/server.log" 2>&1 &
pid=$!
trap 'kill $pid' EXIT
for _ in $(seq 120); do curl -sf http://127.0.0.1:18732/health >/dev/null && break; sleep 2; done
for split in valid train; do
  julia --project="$project" "$script" teacher http://127.0.0.1:18732 "$CORPUS" "$split" "$OUT/teacher-$split.jsonl" \
    "$OUT/m29-$split.jsonl" "$(audit $split)" "$seed"
done
for split in valid train; do
  julia --project="$project" "$script" filter "$CORPUS" "$split" "$OUT/m29-$split.jsonl" "$OUT/teacher-$split.jsonl" "$OUT" \
    "$(audit $split)" "$seed" > "$OUT/table-$split.md"
done
