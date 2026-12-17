// M5.1f. Use only a synthetic fixture. No network or browser storage.
const { chromium } = require('playwright');
const { readFileSync, writeFileSync } = require('node:fs');
const { createHash } = require('node:crypto');
const { cpus } = require('node:os');
const [pkg, bundle, fixture, out] = process.argv.slice(2);
if (!out) throw Error('rebuild.cjs PACKAGE PREVIEW FIXTURE OUTPUT.json');
const files = [pkg+'/recognizer.mjs', pkg+'/recognizer.wasm',
    bundle+'/model.safetensors', bundle+'/model.alphabet.txt', fixture];
const inputs = files.map(file => readFileSync(file));
const hashes = inputs.map(bytes => createHash('sha256').update(bytes).digest('hex'));
const settings = { seed: 1729, epochs: 1, learningRate: 0.003, returnAdapter: true };

(async () => {
    const browser = await chromium.launch();
    try {
        const page = await browser.newPage({ offline: true });
        const cdp = await page.context().newCDPSession(page);
        const profiles = [];
        for (const rate of [1, 4]) {
            await cdp.send('Emulation.setCPUThrottlingRate', { rate });
            for (const count of [50, 200]) {
                const run = await page.evaluate(async ({ count, settings, files: [js, ...data] }) => {
                    const { createRecognizer } = await import('data:text/javascript;base64,' + js);
                    const [wasm, weights, alphabet, bytes] = data.map(s =>
                        Uint8Array.from(atob(s), c => c.charCodeAt(0)));
                    const xml = new TextDecoder().decode(bytes);
                    const doc = new DOMParser().parseFromString(xml, 'application/xml');
                    const text = doc.querySelector('annotation[type="truth"]').textContent;
                    // Distinct deterministic horizontal scales, identical point counts.
                    const samples = Array.from({ length: count }, (_, i) => ({
                        text, ink: xml.replace(/<trace .*?>(.*?)<\/trace>/g, (trace, points) =>
                            trace.replace(points, points.split(', ').map(p =>
                                p.replace(/^\S+/, x => (Number(x)*(0.9+i/1000)).toFixed(7))).join(', '))),
                    }));
                    const reader = await createRecognizer(wasm, { weights, alphabet });
                    await reader.rebuildAdapter(samples.slice(0, 10), settings);
                    const loaded = reader.memoryBytes;
                    const times = [];
                    let checksum;
                    for (let i = 0; i < 3; i++) {
                        const start = performance.now();
                        const result = await reader.rebuildAdapter(samples, settings);
                        times.push(performance.now()-start);
                        if (result.holdout.length !== count/5 || result.updates !== count*0.8)
                            throw Error('wrong split');
                        const digest = result.adapter.slice(-32).join(',');
                        if (i && digest !== checksum) throw Error('non-deterministic rebuild');
                        checksum = digest;
                    }
                    return { loaded, capacity: reader.memoryBytes, times, checksum };
                }, { count, settings, files: inputs.map(b => b.toString('base64')) });
                if (rate === 4 && profiles.find(p => p.count === count).checksum !== run.checksum)
                    throw Error('throttle changed result');
                profiles.push({ rate, count, ...run });
                console.log(rate, count, run.times);
            }
        }
        writeFileSync(out, JSON.stringify({ files, hashes, settings, warmup: 10, cpu: cpus()[0].model,
            node: process.version, chromium: browser.version(),
            playwright: require('playwright/package.json').version, profiles }), { flag: 'wx' });
    } finally {
        await browser.close();
    }
})().catch(error => { console.error(error); process.exitCode = 1; });
