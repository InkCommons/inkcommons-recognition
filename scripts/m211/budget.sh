#!/usr/bin/env bash
# M2.11 browser budget ([budget] of eval/thresholds/m2.11-plucoll.toml): weight
# size, module size and live beam latency of a candidate model, measured with
# the M3.3 harness (crates/wasm/js/bench.mjs) next to the baseline model on
# the same machine. Run from the repository root on a local machine (never on
# the training host), after ./scripts/build-wasm.sh PACKAGE_DIR.
#
#   scripts/m211/budget.sh PACKAGE_DIR CORPUS_DIR OUT_DIR BASE_MODEL_DIR \
#       CANDIDATE_MODEL_DIR WASM_MAX_BYTES [PLAYWRIGHT/index.mjs]
#
# CORPUS_DIR is a synthetic inksynth corpus with test/fr and test/en (the
# M3.3 workload: ten lines each of 1, 3 and 8 words per language; synthetic
# ink only, latency only, no accuracy is read). WASM_MAX_BYTES is the raw
# size of recognizer.wasm built from main at START plus 1 % (amendment 1 of
# the rule). Writes OUT_DIR/{base,candidate}.json and OUT_DIR/budget.json.
# Exit 0: every budget holds; 1: a budget fails; 3: the baseline itself misses
# the live budget, so the host was too loaded and the measurement is void.
set -euo pipefail
pkg=${1:?usage: budget.sh PACKAGE_DIR CORPUS_DIR OUT_DIR BASE_MODEL_DIR CANDIDATE_MODEL_DIR WASM_MAX_BYTES [PLAYWRIGHT]}
corpus=${2:?} out=${3:?} base=${4:?} candidate=${5:?} wasm_max=${6:?}
playwright=${7:-}
[[ $wasm_max =~ ^[0-9]+$ ]] || { echo "WASM_MAX_BYTES must be a byte count" >&2; exit 2; }
mkdir "$out"
for name in base candidate; do
    dir=$base
    [[ $name == candidate ]] && dir=$candidate
    nice -n 19 node crates/wasm/js/bench.mjs "$pkg" "$dir" "$corpus" "$out/$name.json" ${playwright:+"$playwright"} >"$out/$name.log"
done
node --input-type=module - "$pkg" "$out" "$base" "$candidate" "$wasm_max" <<'JS'
import { readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
const [pkg, out, base, candidate, wasmMax] = process.argv.slice(2);
// Live beam p95 budget in ms by words per line, and the weight budget.
const live = { 1: 125, 3: 200, 8: 400 };
const weightsMax = 4 * 2 ** 20;
const p95 = run => {
    const r = run.browserRun ?? run.nodeRun;
    const worst = {};
    for (const [key, s] of Object.entries(r.stats)) {
        const [mode, , words] = key.split('/');
        if (mode === 'beam') worst[words] = Math.max(worst[words] ?? 0, s.p95);
    }
    return { worst, peak: r.peak, maxError: r.maxError, runtime: run.browserRun ? 'chromium' : 'node' };
};
const read = name => JSON.parse(readFileSync(join(out, `${name}.json`)));
const b = p95(read('base')), c = p95(read('candidate'));
const wasm = statSync(join(pkg, 'recognizer.wasm')).size;
const weights = statSync(join(candidate, 'model.safetensors')).size;
const checks = {
    wasm: { bytes: wasm, max: Number(wasmMax), ok: wasm <= Number(wasmMax) },
    weights: { bytes: weights, max: weightsMax, ok: weights <= weightsMax },
    parity: { maxError: c.maxError, ok: c.maxError <= 1e-5 },
    ...Object.fromEntries(Object.entries(live).map(([w, max]) =>
        [`beam_p95_${w}_words`, { ms: c.worst[w], base_ms: b.worst[w], max, ok: c.worst[w] <= max }])),
};
// A host too loaded for the baseline to meet the absolute budget measures
// nothing: repeat on an idle machine (exit 3).
const baseOk = Object.entries(live).every(([w, max]) => b.worst[w] <= max);
const ok = Object.values(checks).every(x => x.ok);
const record = { ok, valid: baseOk, runtime: c.runtime, base, candidate, peak_bytes: { base: b.peak, candidate: c.peak }, checks };
writeFileSync(join(out, 'budget.json'), JSON.stringify(record, null, 2) + '\n');
console.table(checks);
if (!baseOk) console.error("baseline over the live budget: host too loaded, repeat on an idle machine");
process.exit(!baseOk ? 3 : ok ? 0 : 1);
JS
