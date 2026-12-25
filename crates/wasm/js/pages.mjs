// Feed the native example's --probe output through stdin. Optional Chromium
// runner uses an existing local Playwright installation, as in bench.mjs.
// PAGE_RUNS=1 checks each layout once without timing, as in check.sh.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const [wasm, playwright] = process.argv.slice(2);
const input = {
    binary: readFileSync(wasm).toString('base64'),
    cases: readFileSync(0, 'utf8').trim().split('\n').map(line => JSON.parse(line)),
    runs: Number(process.env.PAGE_RUNS ?? 100),
};

async function measure({ binary, cases, runs }) {
    const { instance } = await WebAssembly.instantiate(Uint8Array.from(atob(binary), c => c.charCodeAt(0)));
    const api = instance.exports;
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();
    return cases.map(({ request }) => {
        const times = [];
        let layout;
        for (let i = runs < 100 ? 0 : -10; i < runs; i++) {
            const start = performance.now();
            const bytes = encoder.encode(JSON.stringify(request));
            const ptr = api.reserve(bytes.length);
            if (!ptr) throw new Error('allocation failed');
            new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
            const status = api.analyze_page();
            const text = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr(), api.output_len()));
            if (status) throw new Error(text);
            layout = JSON.parse(text);
            if (i >= 0) times.push(performance.now() - start);
        }
        times.sort((a, b) => a - b);
        const at = q => times[Math.max(0, Math.ceil(q * times.length) - 1)];
        return { layout, p50: at(0.5), p95: at(0.95), bytes: api.memory.buffer.byteLength };
    });
}

function check(rows) {
    for (const [i, { layout, ...stats }] of rows.entries()) {
        assert.deepEqual(layout, input.cases[i].expected);
        console.log(input.cases[i].label, stats);
    }
}

console.log('Node', process.version);
check(await measure(input));
if (playwright) {
    const { chromium } = await import(pathToFileURL(playwright));
    const browser = await chromium.launch();
    try {
        console.log('Chromium', browser.version());
        const page = await browser.newPage({ offline: true });
        check(await page.evaluate(measure, input));
    } finally {
        await browser.close();
    }
}
