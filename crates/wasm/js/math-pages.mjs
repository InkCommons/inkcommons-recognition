// Maths pages in WebAssembly (M5.2 follow-up, #145): `recognizePage` reads
// whole pages, as page analysis proposes their maths regions, in Node and
// optionally headless Chromium, and must match native Rust.
// Run from the repository root. See eval/reports/m5.2-math-regions.md.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compareMath } from './math-parity.mjs';

const [pkg, pairs, context, corpus, split, pages, out, playwright] = process.argv.slice(2);
if (!out) throw new Error('expected PACKAGE PAIRS_DIR CONTEXT_DIR CORPUS SPLIT PAGES OUTPUT.json [PLAYWRIGHT/index.mjs]');
const sha = data => createHash('sha256').update(data).digest('hex');
const read = (dir, name) => readFileSync(join(dir, name));
const native = execFileSync('cargo', [
    'run', '--quiet', '--locked', '--release', '-p', 'inkcommons-wasm',
    '--example', 'math_pages', '--', pairs, context, corpus, split, pages,
], { encoding: 'utf8', maxBuffer: 256 << 20 }).trim().split('\n').map(line => JSON.parse(line));
const files = {
    wasm: read(pkg, 'math.wasm'), wrapper: read(pkg, 'math.mjs'),
    pairs: read(pairs, 'pairs.safetensors'), pairsAlphabet: read(pairs, 'pairs.alphabet.txt'),
    context: read(context, 'context.safetensors'), contextAlphabet: read(context, 'context.alphabet.txt'),
};
const repeats = 3;
const input = {
    pages: native.map(row => row.strokes), repeats,
    ...Object.fromEntries(Object.entries(files).map(([k, v]) => [k, v.toString('base64')])),
};

// Identical code inside Node and Chromium.
async function measure({ wasm, wrapper, pairs, pairsAlphabet, context, contextAlphabet, pages, repeats }) {
    const { createMathRecognizer } = await import('data:text/javascript;base64,' + wrapper);
    const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
    const reader = await createMathRecognizer(bytes(wasm), {
        pairs: bytes(pairs), pairsAlphabet: bytes(pairsAlphabet),
        context: bytes(context), contextAlphabet: bytes(contextAlphabet),
        model: { id: 'inkcommons-math-stroke-model', version: 'm8.8-local' },
    });
    const ink = pages.map(page => page.map(stroke => stroke.map(([x, y]) => ({ x, y }))));
    const samples = [];
    for (let pass = -1; pass < repeats; pass++) {
        for (const [i, strokes] of ink.entries()) {
            const before = performance.now();
            const result = await reader.recognizePage(strokes, { maxCandidates: 1 });
            const ms = performance.now() - before;
            if (pass >= 0) samples.push({ i, ms, result: pass === 0 ? result : undefined });
        }
    }
    return { samples, memory: reader.memoryBytes };
}

function summarize(result) {
    let maxError = 0;
    for (const sample of result.samples) {
        if (sample.result) {
            maxError = Math.max(maxError, compareMath(sample.result, native[sample.i].one));
            delete sample.result;
        }
    }
    const ms = result.samples.map(s => s.ms).sort((a, b) => a - b);
    const q = p => ms[Math.ceil(p * ms.length) - 1];
    const stats = { calls: ms.length, p50: q(0.5), p95: q(0.95), max: ms.at(-1), memory: result.memory, maxError };
    console.log(stats);
    return stats;
}

// Formulas whose region has exactly their strokes and reads to their LaTeX.
let formulas = 0, exact = 0;
for (const row of native) {
    for (const truth of row.truth) {
        formulas++;
        const i = row.one.layout.math.findIndex(r => r.join() === [...truth.strokes].sort((a, b) => a - b).join());
        if (i >= 0 && row.one.math[i].result.candidates[0]?.latex === truth.latex) exact++;
    }
}
const report = {
    runner: sha(readFileSync(new URL(import.meta.url))),
    selector: sha(readFileSync('crates/wasm/examples/math_pages.rs')),
    date: new Date(), node: process.version, pkg, pairs, context, corpus, split, pages: native.length,
    repeats, build: read(pkg, 'build.txt').toString(), index: sha(read(join(corpus, split), 'index.jsonl')),
    hashes: Object.fromEntries(Object.entries(files).map(([k, v]) => [k, sha(v)])),
    strokes: native.reduce((n, row) => n + row.strokes.length, 0),
    regions: native.reduce((n, row) => n + row.one.layout.math.length, 0),
    formulas, exactLatex: exact,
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
console.log({ pages: report.pages, regions: report.regions, formulas, exactLatex: exact });
writeFileSync(out, JSON.stringify(report, null, 2) + '\n');
