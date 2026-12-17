// Private Chromium probe. See eval/reports/m7.4-offline-baseline.md.
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';

const [wasm, model, corpus, greedy, out, playwright] = process.argv.slice(2);
if (!playwright) throw new Error('expected WASM MODEL_DIR CORPUS GREEDY_DIR OUT.json PLAYWRIGHT/index.mjs');
const { chromium } = await import(pathToFileURL(playwright));
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const files = {
    binary: readFileSync(wasm),
    weights: readFileSync(join(model, 'model.safetensors')),
    alphabet: readFileSync(join(model, 'model.alphabet.txt')),
};
const run = JSON.parse(readFileSync(join(greedy, 'run.json')));
if (run.decoder !== 'greedy' || run.model_sha256 !== sha(files.weights)
    || run.alphabet_sha256 !== sha(files.alphabet)) throw new Error('wrong native run');
const hyps = new Map(readFileSync(join(greedy, 'hyps.tsv'), 'utf8').replace(/\n$/, '').split('\n')
    .map(row => row.split('\t')));
const lines = [];
for (const language of ['fr', 'en']) {
    const index = readFileSync(join(corpus, 'test', language, 'index.jsonl'), 'utf8');
    if (sha(index) !== run.index_sha256[language]) throw new Error('wrong test index');
    const rows = index.trim().split('\n').map(row => JSON.parse(row));
    for (const words of [3, 8]) {
        const sample = rows.filter(r => r.text.trim().split(/\s+/u).length === words).slice(0, 5);
        if (sample.length !== 5) throw new Error('not enough lines');
        for (const { id, path } of sample) {
            lines.push({ id, language, words, expected: hyps.get(String(id)),
                png: readFileSync(join(corpus, path)).toString('base64') });
        }
    }
}

async function measure({ binary, weights, alphabet, lines, passes }) {
    const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
    // Decode PNG outside the timed region. The Rust API starts at packed RGB.
    for (const line of lines) {
        const image = await createImageBitmap(new Blob([bytes(line.png)], { type: 'image/png' }));
        const { width, height } = image;
        const ctx = new OffscreenCanvas(width, height).getContext('2d');
        ctx.drawImage(image, 0, 0);
        const rgba = ctx.getImageData(0, 0, width, height).data;
        Object.assign(line, { width, height, rgb: rgba.filter((_, i) => i % 4 !== 3) });
        image.close();
    }
    const decoder = new TextDecoder();
    const wasm = bytes(binary), w = bytes(weights), a = bytes(alphabet);
    const start = performance.now();
    const { instance } = await WebAssembly.instantiate(wasm);
    const api = instance.exports;
    function put(n) {
        const ptr = api.reserve(n);
        if (!ptr) throw new Error('allocation failed');
        return new Uint8Array(api.memory.buffer, ptr, n);
    }
    function result(status) {
        const value = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr(), api.output_len()));
        if (status) throw new Error(value);
        return value;
    }
    const buffer = put(w.length + a.length);
    buffer.set(w);
    buffer.set(a, w.length);
    result(api.load_image_model(w.length));
    const loadMs = performance.now() - start;
    const times = [];
    for (let pass = -1; pass < passes; pass++) {
        for (const { width, height, rgb, language, words, id, expected } of lines) {
            const before = performance.now();
            put(rgb.length).set(rgb);
            const reading = JSON.parse(result(api.read_line(width, height, language === 'en')));
            const ms = performance.now() - before;
            if ((reading.candidates[0]?.text ?? '') !== expected) throw new Error('native mismatch ' + id);
            if (pass >= 0) times.push({ id, words, language, ms });
        }
    }
    return { loadMs, peakBytes: api.memory.buffer.byteLength, times };
}

const browser = await chromium.launch();
try {
    const page = await browser.newPage({ offline: true });
    const passes = 4;
    const stats = await page.evaluate(measure, { lines, passes,
        ...Object.fromEntries(Object.entries(files).map(([k, v]) => [k, v.toString('base64')])) });
    const hashes = Object.fromEntries(Object.entries(files).map(([k, v]) => [k, sha(v)]));
    writeFileSync(out, JSON.stringify({ wasm, model, corpus, greedy, hashes, passes, warmup: 1,
        chromium: browser.version(), node: process.version, index: run.index_sha256, ...stats }));
    console.log(browser.version(), stats.loadMs, stats.peakBytes);
    for (const words of [3, 8]) {
        const ms = stats.times.filter(t => t.words === words).map(t => t.ms).sort((a, b) => a - b);
        const q = p => ms[Math.ceil(p * ms.length) - 1];
        console.log({ words, n: ms.length, p50: q(0.5), p95: q(0.95) });
    }
} finally {
    await browser.close();
}
