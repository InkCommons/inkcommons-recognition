#!/bin/sh
# Serve the teacher with llama-server, read every rendered image under DATA,
# then stop the server. Run inside the job's memory-capped scope, from the
# pilot directory (models/, src/, out/). Resumes an interrupted OUT file.
# usage: DATA=data OUT=qwen3vl4b sh teacher-job.sh
set -eu
mkdir -p out
# One slot, a 2,048-token context and no prompt cache in RAM: the job stays
# near 3 GB. The defaults (4 slots, prompt cache) passed a 4 GB cap.
llama-server -m models/Qwen3VL-4B-Instruct-Q4_K_M.gguf \
  --mmproj models/mmproj-Qwen3VL-4B-Instruct-Q8_0.gguf \
  -t 8 -np 1 -c 2048 --cache-ram 0 -fa on -ctk q8_0 -ctv q8_0 \
  --host 127.0.0.1 --port 18731 --no-webui > out/server.log 2>&1 &
pid=$!
trap 'kill $pid' EXIT
for _ in $(seq 120); do curl -sf http://127.0.0.1:18731/health >/dev/null && break; sleep 2; done
julia --project="${JULIA_PROJECT:-src/ml}" src/ml/scripts/teacher_pilot.jl teacher http://127.0.0.1:18731 "${DATA:-data}" "out/${OUT:-qwen3vl4b}.jsonl"
