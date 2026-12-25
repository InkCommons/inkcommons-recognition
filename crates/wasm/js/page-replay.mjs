// Replay synthetic pages stroke by stroke through the Wasm page probe and
// time the changed-line preview and the final reading of every edit (#325).
// Checks every reply against native Rust. Optional Chromium runner with an
// existing local Playwright installation, as in bench.mjs.
//
// page_replay emit m22 FIXTURE.json
// node page-replay.mjs PROBE.wasm FIXTURE.json [REPETITIONS] [PLAYWRIGHT_INDEX_MJS]
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { compare } from './parity.mjs';

const [wasm, fixturePath, repetitions = '5', playwright] = process.argv.slice(2);
const fixture = JSON.parse(readFileSync(fixturePath, 'utf8'));
const input = {
    binary: readFileSync(wasm).toString('base64'),
    weights: fixture.weights,
    alphabet: fixture.alphabet,
    pages: fixture.pages.map(({ label, languages, ruling, ids, strokes }) => ({ label, languages, ruling, ids, strokes })),
    repetitions: Number(repetitions),
};

// Self-contained: also runs inside the browser page.
async function replay({ binary, weights, alphabet, pages, repetitions }) {
    const bytes = Uint8Array.from(atob(binary), c => c.charCodeAt(0));
    const { instance } = await WebAssembly.instantiate(bytes);
    const api = instance.exports;
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();
    const send = data => {
        const ptr = api.reserve(data.length);
        if (!ptr) throw new Error('allocation failed');
        new Uint8Array(api.memory.buffer, ptr, data.length).set(data);
    };
    const call = (name, request) => {
        send(encoder.encode(JSON.stringify(request)));
        const status = api[name]();
        const text = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr(), api.output_len()));
        if (status) throw new Error(text);
        return text ? JSON.parse(text) : null;
    };
    const model = Uint8Array.from(weights.match(/../g), h => parseInt(h, 16));
    const names = encoder.encode(alphabet);
    const packed = new Uint8Array(model.length + names.length);
    packed.set(model);
    packed.set(names, model.length);
    send(packed);
    if (api.load(model.length, names.length, 0, 0)) throw new Error('model load failed');
    const flat = strokes => {
        const out = { x: [], y: [], t: [], pressure: [], offsets: [0] };
        for (const s of strokes) {
            out.x.push(...s.x);
            out.y.push(...s.y);
            out.t.push(...s.t);
            out.pressure.push(...s.pressure);
            out.offsets.push(out.x.length);
        }
        return out;
    };
    const run = keep => pages.map(({ languages, ruling, ids, strokes }) => {
        call('page_open', { languages });
        const steps = [];
        for (let n = 1; n <= strokes.length; n++) {
            const edit = { revision: n, flat: flat(strokes.slice(0, n)), ids: ids.slice(0, n), ruling };
            const start = performance.now();
            const preview = call('page_preview', edit);
            const middle = performance.now();
            const final = call('page_update', edit);
            const end = performance.now();
            steps.push({
                previewMs: middle - start,
                finalMs: end - middle,
                changed: preview.results.filter(r => r.partial).length,
                ...(keep ? { preview, final } : {}),
            });
        }
        return steps;
    });
    run(false); // warm-up
    const runs = [];
    for (let r = 0; r < repetitions; r++) runs.push(run(r === 0));
    return { runs, memory: api.memory.buffer.byteLength };
}

function samePage(actual, expected) {
    assert.deepEqual(actual.layout, expected.layout);
    assert.equal(actual.results.length, expected.results.length);
    let delta = 0;
    for (const [i, r] of actual.results.entries()) delta = Math.max(delta, compare(r, expected.results[i]));
    return delta;
}

function report(name, { runs, memory }) {
    let delta = 0;
    for (const [p, steps] of runs[0].entries()) {
        for (const [i, step] of steps.entries()) {
            delta = Math.max(delta, samePage(step.preview, fixture.pages[p].previews[i]));
            delta = Math.max(delta, samePage(step.final, fixture.pages[p].finals[i]));
        }
    }
    const steps = runs.flat(2);
    const rank = (values, q) => {
        const sorted = [...values].sort((a, b) => a - b);
        return sorted[Math.max(1, Math.ceil(q * sorted.length)) - 1];
    };
    const row = values => ({
        p50: +rank(values, 0.5).toFixed(2), p95: +rank(values, 0.95).toFixed(2), max: +rank(values, 1).toFixed(2),
    });
    console.log(name, JSON.stringify({
        model: fixture.model,
        edits: steps.length,
        changedLines: [0, 1, 2, 3].map(k => steps.filter(s => Math.min(s.changed, 3) === k).length),
        previewMs: row(steps.map(s => s.previewMs)),
        finalMs: row(steps.map(s => s.finalMs)),
        editToFinalMs: row(steps.map(s => s.previewMs + s.finalMs)),
        linearMemory: memory,
        maxScoreDelta: delta,
    }));
}

report(`Node ${process.version}`, await replay(input));
if (playwright) {
    const { chromium } = await import(pathToFileURL(playwright));
    const browser = await chromium.launch();
    try {
        const page = await browser.newPage({ offline: true });
        report(`Chromium ${browser.version()}`, await page.evaluate(replay, input));
    } finally {
        await browser.close();
    }
}
