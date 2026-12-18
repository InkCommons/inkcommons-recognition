// Cost of debug runs (ADR 0029). Run from the repository root:
//   node crates/wasm/js/debug-bench.mjs PACKAGE MODEL_DIR INK_DIR... [--baseline OLD_PACKAGE]
// MODEL_DIR holds model.safetensors, model.alphabet.txt and lm/fr-4.lm.
// Every *.inkml file under the INK_DIRs is read once per pass. With
// --baseline, plain requests are also timed on another package to check
// that recognition without debug did not slow down.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const args = process.argv.slice(2);
const at = args.indexOf('--baseline');
const baseline = at >= 0 ? args.splice(at, 2)[1] : undefined;
const [pkg, model, ...dirs] = args;
if (!dirs.length) throw new Error('expected PACKAGE MODEL_DIR INK_DIR... [--baseline OLD_PACKAGE]');
const inkml = dir => readdirSync(dir).flatMap(name => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return inkml(path);
    return name.endsWith('.inkml') ? [readFileSync(path, 'utf8')] : [];
});
const lines = dirs.flatMap(inkml);
const files = {
    weights: readFileSync(join(model, 'model.safetensors')),
    alphabet: readFileSync(join(model, 'model.alphabet.txt')),
    lm: readFileSync(join(model, 'lm', 'fr-4.lm')),
};
const options = { languages: ['fr'] };

async function reader(dir) {
    const { createRecognizer } = await import(pathToFileURL(join(dir, 'recognizer.mjs')));
    return createRecognizer(readFileSync(join(dir, 'recognizer.wasm')), files);
}

const quantile = (values, q) => {
    const sorted = [...values].sort((a, b) => a - b);
    return sorted[Math.round((sorted.length - 1) * q)];
};
const summary = values => ({
    median: +quantile(values, 0.5).toFixed(3), p95: +quantile(values, 0.95).toFixed(3),
});
const time = async f => {
    const start = performance.now();
    const value = await f();
    return [performance.now() - start, value];
};

const current = await reader(pkg);
const previous = baseline && await reader(baseline);
const warmup = 1, repeats = 5;
const plain = [], debug = [], ratio = [], old = [], bytes = [], frames = [];
const stages = {};
for (let pass = -warmup; pass < repeats; pass++) {
    for (const xml of lines) {
        // Interleave so that both modes see the same machine state.
        const [a, result] = await time(() => current.recognizeInkML(xml, options));
        const [b, traced] = await time(() => current.recognizeInkML(xml, { ...options, debug: true }));
        if (JSON.stringify(result) !== JSON.stringify(traced)) throw new Error('debug changed a result');
        const c = previous && (await time(() => previous.recognizeInkML(xml, options)))[0];
        if (pass < 0) continue;
        plain.push(a);
        debug.push(b);
        ratio.push(b / a);
        if (previous) old.push(c);
        if (pass === 0) {
            bytes.push(JSON.stringify(traced.debug).length);
            frames.push(traced.debug.frames.count);
        }
        for (const [stage, ms] of Object.entries(traced.debug.timings)) (stages[stage] ??= []).push(ms);
    }
}
console.log(JSON.stringify({
    lines: lines.length, repeats, node: process.version,
    plainMs: summary(plain), debugMs: summary(debug), debugOverPlain: summary(ratio),
    baselinePlainMs: previous ? summary(old) : undefined,
    frames: summary(frames), debugJsonBytes: summary(bytes),
    stagesMs: Object.fromEntries(Object.entries(stages).map(([k, v]) => [k, summary(v)])),
}, null, 2));
