// Run from the repository root. See eval/reports/m8.10-math-wasm-budget.md.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { arch, cpus, release, totalmem } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compareMath } from './math-parity.mjs';

const [pkg, pairs, context, corpus, split, out, playwright] = process.argv.slice(2);
if (!out) throw new Error('expected PACKAGE PAIRS_DIR CONTEXT_DIR CORPUS SPLIT OUTPUT.json [PLAYWRIGHT/index.mjs]');
const sha = data => createHash('sha256').update(data).digest('hex');
const read = (dir, name) => readFileSync(join(dir, name));
const native = execFileSync('cargo', [
    'run', '--quiet', '--locked', '--release', '-p', 'inkcommons-wasm',
    '--example', 'math_lines', '--', pairs, context, corpus, split,
], { encoding: 'utf8', maxBuffer: 64 << 20 }).trim().split('\n').map(line => JSON.parse(line));
const files = {
    wasm: read(pkg, 'math.wasm'), wrapper: read(pkg, 'math.mjs'),
    pairs: read(pairs, 'pairs.safetensors'), pairsAlphabet: read(pairs, 'pairs.alphabet.txt'),
    context: read(context, 'context.safetensors'), contextAlphabet: read(context, 'context.alphabet.txt'),
};
const warmup = 1, repeats = 4;
const input = {
    lines: native.map(row => row.strokes), warmup, repeats,
    ...Object.fromEntries(Object.entries(files).map(([k, v]) => [k, v.toString('base64')])),
};

// Identical code inside Node and Chromium. File I/O, transport, base64 decoding
// and importing the wrapper all happen before the first timer starts.
async function measure({ wasm, wrapper, pairs, pairsAlphabet, context, contextAlphabet, lines, warmup, repeats }) {
    const { createMathRecognizer } = await import('data:text/javascript;base64,' + wrapper);
    const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
    const binary = bytes(wasm);
    const model = {
        pairs: bytes(pairs), pairsAlphabet: bytes(pairsAlphabet),
        context: bytes(context), contextAlphabet: bytes(contextAlphabet),
        model: { id: 'inkcommons-math-stroke-model', version: 'm8.8-local' },
    };
    const ink = lines.map(line => line.map(stroke => stroke.map(([x, y]) => ({ x, y }))));
    const start = performance.now();
    const reader = await createMathRecognizer(binary, model);
    const loaded = performance.now();
    const loadedBytes = reader.memoryBytes;
    await reader.recognize(ink[0], { maxCandidates: 1 });
    const first = performance.now();
    const samples = [];
    for (const mode of ['one', 'five']) {
        const maxCandidates = mode === 'one' ? 1 : 5;
        for (let pass = -warmup; pass < repeats; pass++) {
            for (const [i, strokes] of ink.entries()) {
                const before = performance.now();
                const result = await reader.recognize(strokes, { maxCandidates });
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
            maxError = Math.max(maxError, compareMath(sample.result, row[mode]));
            delete sample.result;
        }
        const key = [mode, row.group].join('/');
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
    selector: sha(readFileSync('crates/wasm/examples/math_lines.rs')),
    date: new Date(), cpu: cpus()[0].model, ram: totalmem(), os: [process.platform, release(), arch()],
    node: process.version, v8: process.versions.v8, pkg, pairs, context, corpus, split, warmup, repeats,
    build: read(pkg, 'build.txt').toString(), manifest: sha(read(corpus, 'manifest.json')),
    index: sha(read(join(corpus, split), 'index.jsonl')),
    hashes: Object.fromEntries(Object.entries(files).map(([k, v]) => [k, sha(v)])),
    inputs: native.map(({ one, five, strokes, ...row }) => ({
        ...row, strokes: strokes.length, exact: one.candidates[0].latex === row.latex,
    })),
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
