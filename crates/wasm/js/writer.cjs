// Private M5.1a probe. Use synthetic fixtures only. No page requests.
const { chromium } = require('playwright');
const { readFileSync, writeFileSync } = require('node:fs');
const { createHash } = require('node:crypto');
const [wasm, bundle, xml, out] = process.argv.slice(2);
if (!out) throw Error('writer.cjs WASM PREVIEW FIXTURE OUTPUT.json');
const files = [wasm, bundle+'/model.safetensors', bundle+'/model.alphabet.txt', xml];
const inputs = files.map(file => readFileSync(file));
const hashes = inputs.map(bytes => createHash('sha256').update(bytes).digest('hex'));

(async () => {
    const browser = await chromium.launch();
    try {
        const page = await browser.newPage({ offline: true });
        const cdp = await page.context().newCDPSession(page);
        const profiles = [];
        for (const rate of [1, 4]) {
            await cdp.send('Emulation.setCPUThrottlingRate', { rate });
            const run = await page.evaluate(async data => {
                const [wasm, weights, alphabet, xml] = data.map(s =>
                    Uint8Array.from(atob(s), c => c.charCodeAt(0)));
                const { instance } = await WebAssembly.instantiate(wasm, {});
                const e = instance.exports;
                const bytes = () => e.memory.buffer.byteLength;
                function put(...arrays) {
                    const ptr = e.reserve(arrays.reduce((n,a) => n+a.length, 0));
                    if (!ptr) throw Error('allocation failed');
                    let pos = ptr;
                    for (const a of arrays) {
                        new Uint8Array(e.memory.buffer).set(a, pos);
                        pos += a.length;
                    }
                }
                function read(status) {
                    const value = new TextDecoder().decode(new Uint8Array(
                        e.memory.buffer, e.output_ptr(), e.output_len()));
                    if (status) throw Error(value);
                    return JSON.parse(value);
                }
                put(weights, alphabet);
                read(e.writer_init(weights.length));
                const loaded = bytes();
                const times = [], loss = [], capacity = [];
                let frames;
                for (let i=0; i<60; i++) {
                    const start = performance.now();
                    put(xml);
                    const [n, value] = read(e.writer_step());
                    const elapsed = performance.now()-start;
                    frames = n;
                    if (i>=10) times.push(elapsed);
                    capacity.push(bytes());
                    loss.push(value);
                }
                if (!(loss.at(-1) < loss[0])) throw Error('loss did not fall');
                const sorted = times.toSorted((a,b) => a-b);
                return { loaded, frames, capacity, loss, warmup: 10, times,
                    median: (sorted[24]+sorted[25])/2, p95: sorted[47] };
            }, inputs.map(bytes => bytes.toString('base64')));
            profiles.push({ rate, ...run });
        }
        const result = { files, hashes, node: process.version, chromium: browser.version(),
            playwright: require('playwright/package.json').version, profiles };
        writeFileSync(out, JSON.stringify(result), { flag: 'wx' });
    } finally {
        await browser.close();
    }
})();
