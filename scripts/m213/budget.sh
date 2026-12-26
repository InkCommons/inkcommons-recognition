#!/usr/bin/env bash
# M2.13 budget, the LAST step, on an idle machine ([budget] of
# eval/thresholds/m2.13-lines.toml, ADR 0053; it may follow the test
# reading, and the grade waits for it): module and weight sizes and
# the idle latency of the candidate next to M2.9, in the same session, with
# the M3.3 harness (crates/wasm/js/bench.mjs). Run from the repository root
# on the maintainer's machine when idle, or in CI; never on the training
# host. Build the package from main at START first (./scripts/build-wasm.sh).
#
#   scripts/m213/budget.sh PACKAGE_DIR CORPUS_DIR OUT_DIR M29_MODEL_DIR CANDIDATE_MODEL_DIR PLAYWRIGHT/index.mjs
#
# CORPUS_DIR is the M2.9 tablet corpus (data/generated/m24c/tablet): the
# harness reads ten lines each of 1, 3 and 8 words per language from its
# valid split (synthetic ink, latency only, no accuracy is read). Idle: the
# 1-minute load is below 2 at three checks 20 s apart, else exit 4 before
# measuring. Writes OUT_DIR/{m2.9,candidate}.json, OUT_DIR/loads.txt and
# OUT_DIR/budget.json. Exit 0: every budget holds; 1: a budget fails; 3: M2.9
# itself misses the live budget, so the measurement is void (repeat it); 4:
# the machine is not idle.
set -euo pipefail
[ $# = 6 ] || { sed -n 2,20p "$0" >&2; exit 2; }
pkg=$1 corpus=$2 out=$3 base=$4 candidate=$5 playwright=$6
mkdir "$out"
for i in 1 2 3; do
  load=$(cut -d' ' -f1 /proc/loadavg)
  echo "$(date -u +%FT%TZ) $load" >> "$out/loads.txt"
  awk -v l="$load" 'BEGIN { exit !(l < 2) }' || { echo "load $load: not idle, measure later" >&2; exit 4; }
  [ $i = 3 ] || sleep 20
done
for name in m2.9 candidate; do
  dir=$base
  [[ $name == candidate ]] && dir=$candidate
  node crates/wasm/js/bench.mjs "$pkg" "$dir" "$corpus" "$out/$name.json" "$playwright" \
    --split valid --lm models/m24c/lm --native-time --repeats 8 > "$out/$name.log"
done
echo "$(date -u +%FT%TZ) $(cut -d' ' -f1 /proc/loadavg) (after)" >> "$out/loads.txt"
node --input-type=module - "$pkg" "$out" "$candidate" <<'JS'
import { readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
const [pkg, out, candidate] = process.argv.slice(2);
// [budget]: Chromium p95 in ms by words per line, live (beam with LM) and
// the final reading with TTA-3; module and weight sizes.
const live = { 1: 125, 3: 200, 8: 400 };
const final = { 1: 400, 3: 700, 8: 1500 };
const wasmMax = 1000000, weightsMax = 4 * 2 ** 20;
const worst = (run, mode) => {
    const w = {};
    for (const [key, s] of Object.entries(run.browserRun.stats)) {
        const [m, , words] = key.split('/');
        if (m === mode) w[words] = Math.max(w[words] ?? 0, s.p95);
    }
    return w;
};
const read = name => JSON.parse(readFileSync(join(out, `${name}.json`)));
const b = read('m2.9'), c = read('candidate');
if (!b.browserRun || !c.browserRun) throw new Error('no Chromium run: pass the Playwright module');
const [bLive, cLive, cFinal] = [worst(b, 'lm'), worst(c, 'lm'), worst(c, 'lm_tta3')];
const wasm = statSync(join(pkg, 'recognizer.wasm')).size;
const weights = statSync(join(candidate, 'model.safetensors')).size;
const checks = {
    wasm: { bytes: wasm, max: wasmMax, ok: wasm <= wasmMax },
    weights: { bytes: weights, max: weightsMax, ok: weights <= weightsMax },
    parity: { maxError: c.browserRun.maxError, ok: c.browserRun.maxError <= 1e-5 },
    ...Object.fromEntries(Object.entries(live).map(([w, max]) =>
        [`live_p95_${w}_words`, { ms: cLive[w], m29_ms: bLive[w], max, ok: cLive[w] <= max }])),
    ...Object.fromEntries(Object.entries(final).map(([w, max]) =>
        [`final_tta3_p95_${w}_words`, { ms: cFinal[w], max, ok: cFinal[w] <= max }])),
};
// A host too loaded for M2.9 to meet the live budget measures nothing.
const valid = Object.entries(live).every(([w, max]) => bLive[w] <= max);
const ok = Object.values(checks).every(x => x.ok);
const loads = readFileSync(join(out, 'loads.txt'), 'utf8').trim().split('\n');
writeFileSync(join(out, 'budget.json'), JSON.stringify({ ok, valid, runtime: 'chromium', loads, checks }, null, 2) + '\n');
console.table(checks);
process.exit(!valid ? 3 : ok ? 0 : 1);
JS
