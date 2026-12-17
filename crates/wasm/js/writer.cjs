// M5.1c. Synthetic fixtures only. No page requests.
const { chromium } = require('playwright');
const { readFileSync, writeFileSync } = require('node:fs');
const { createHash } = require('node:crypto');
const [pkg, bundle, xml, out] = process.argv.slice(2);
if (!out) throw Error('writer.cjs PACKAGE PREVIEW FIXTURE OUTPUT.json');
const files = [pkg+'/recognizer.mjs', pkg+'/recognizer.wasm',
    bundle+'/model.safetensors', bundle+'/model.alphabet.txt', xml];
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
            const run = await page.evaluate(async ([js, ...data]) => {
                const { createRecognizer } = await import('data:text/javascript;base64,' + js);
                const [wasm, weights, alphabet, bytes] = data.map(s =>
                    Uint8Array.from(atob(s), c => c.charCodeAt(0)));
                const xml = new TextDecoder().decode(bytes);
                const doc = new DOMParser().parseFromString(xml, 'application/xml');
                const text = doc.querySelector('annotation[type="truth"]').textContent;
                const reader = await createRecognizer(wasm, { weights, alphabet });
                const seed = 1729;
                const writer = await reader.createAdapter({ seed });
                const loaded = reader.memoryBytes;
                const times = [], loss = [], capacity = [];
                let frames;
                for (let i=0; i<60; i++) {
                    const start = performance.now();
                    await writer.addConfirmed(xml, text);
                    const step = await writer.update();
                    const elapsed = performance.now()-start;
                    frames = step.frames;
                    if (i>=10) times.push(elapsed);
                    capacity.push(reader.memoryBytes);
                    loss.push(step.loss);
                }
                if (!(loss.at(-1) < loss[0])) throw Error('loss did not fall');
                const read = async r => JSON.stringify(await r.recognizeInkML(xml));
                const adapted = await read(writer);
                const saved = await writer.exportBytes();
                await writer.reset();
                if (await read(writer) !== await read(reader)) throw Error('reset mismatch');
                await writer.importBytes(saved);
                if (await read(writer) !== adapted) throw Error('import mismatch');
                writer.dispose();
                const sorted = times.toSorted((a,b) => a-b);
                return { seed, loaded, frames, capacity, loss, warmup: 10, times,
                    adapterBytes: saved.length, median: (sorted[24]+sorted[25])/2, p95: sorted[47] };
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
