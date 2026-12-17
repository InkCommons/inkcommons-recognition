// Run from the repository root. See eval/reports/m3.3-wasm-budget.md.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { arch, cpus, release, totalmem } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compare } from './parity.mjs';

const [pkg, model, corpus, out, playwright] = process.argv.slice(2);
if (!out) throw new Error('expected PACKAGE MODEL_DIR CORPUS_DIR OUTPUT.json [PLAYWRIGHT/index.mjs]');
const sha = data => createHash('sha256').update(data).digest('hex');
const read = (dir, name) => readFileSync(join(dir, name));
const native = execFileSync('cargo', [
    'run', '--quiet', '--locked', '--release', '-p', 'inkcommons-wasm',
    '--example', 'lines', '--', model, corpus,
], { encoding: 'utf8', maxBuffer: 16 << 20 }).trim().split('\n').map(line => JSON.parse(line));
const files = {
    wasm: read(pkg, 'recognizer.wasm'), wrapper: read(pkg, 'recognizer.mjs'),
    weights: read(model, 'model.safetensors'), alphabet: read(model, 'model.alphabet.txt'),
};
const lines = native.map(({ path }) => read(corpus, path).toString('utf8'));
const warmup = 1, repeats = 4;
const input = {
    lines, warmup, repeats, languages: native.map(row => row.language),
    ...Object.fromEntries(Object.entries(files).map(([k, v]) => [k, v.toString('base64')])),
};

// Identical code inside Node and Chromium. File I/O, transport, base64 decoding
// and importing the wrapper all happen before the first timer starts.
async function measure({ wasm, wrapper, weights, alphabet, lines, languages, warmup, repeats }) {
    const { createRecognizer } = await import('data:text/javascript;base64,' + wrapper);
    const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
    const binary = bytes(wasm);
    const model = { weights: bytes(weights), alphabet: bytes(alphabet) };
    const start = performance.now();
    const reader = await createRecognizer(binary, model);
    const loaded = performance.now();
    const loadedBytes = reader.memoryBytes;
    await reader.recognizeInkML(lines[0], { languages: [languages[0]] });
    const first = performance.now();
    const samples = [];
    for (const mode of ['beam', 'greedy']) {
        for (let pass = -warmup; pass < repeats; pass++) {
            for (const [i, xml] of lines.entries()) {
                const options = { languages: [languages[i]], greedy: mode === 'greedy' };
                const before = performance.now();
                const result = await reader.recognizeInkML(xml, options);
                const ms = performance.now() - before;
                if (pass >= 0) samples.push({
                    i, mode, ms, memory: reader.memoryBytes, result: pass === 0 ? result : undefined,
                });
            }
        }
    }
    return { loadMs: loaded - start, firstMs: first - loaded, loadedBytes, samples };
}

function summarize(result) {
    const groups = {};
    let maxError = 0;
    for (const sample of result.samples) {
        const { i, mode, ms } = sample;
        const row = native[i];
        if (sample.result) {
            maxError = Math.max(maxError, compare(sample.result, row[mode]));
            delete sample.result;
        }
        const key = [mode, row.language, row.words].join('/');
        (groups[key] ??= []).push(ms);
    }
    const stats = {};
    for (const [key, values] of Object.entries(groups).sort()) {
        values.sort((a, b) => a - b);
        const q = p => values[Math.ceil(p * values.length) - 1];
        stats[key] = { n: values.length, p50: q(0.5), p95: q(0.95) };
    }
    const peak = Math.max(...result.samples.map(s => s.memory));
    console.log({ ...result, samples: result.samples.length, maxError, peak });
    console.table(stats);
    return { ...result, maxError, peak, stats };
}

const report = {
    runner: sha(readFileSync(new URL(import.meta.url))),
    selector: sha(readFileSync('crates/wasm/examples/lines.rs')),
    date: new Date(), cpu: cpus()[0].model, ram: totalmem(), os: [process.platform, release(), arch()],
    node: process.version, v8: process.versions.v8, pkg, model, corpus, warmup, repeats,
    build: read(pkg, 'build.txt').toString(), manifest: sha(read(corpus, 'manifest.json')),
    hashes: Object.fromEntries(Object.entries(files).map(([k, v]) => [k, sha(v)])),
    inputs: native.map(({ beam, greedy, ...row }, i) => ({ ...row, sha256: sha(lines[i]) })),
    nodeRun: summarize(await measure(input)),
};
if (playwright) {
    report.playwright = JSON.parse(readFileSync(join(playwright, '..', 'package.json'))).version;
    const { chromium } = await import(pathToFileURL(playwright));
    const browser = await chromium.launch();
    try {
        report.chromium = browser.version();
        const page = await browser.newPage({ offline: true });
        report.browserRun = summarize(await page.evaluate(measure, input));
    } finally {
        await browser.close();
    }
}
writeFileSync(out, JSON.stringify(report, null, 2) + '\n');
