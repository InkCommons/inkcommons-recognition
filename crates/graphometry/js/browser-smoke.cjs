// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright');

(async () => {
    const wasm = process.argv[2];
    if (!wasm) throw Error('usage: node browser-smoke.cjs WASM');
    const binary = fs.readFileSync(wasm);
    const wrapper = fs.readFileSync(path.join(__dirname, 'graphometry.mjs'));
    const unexpected = [];
    const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROMIUM_BIN });
    try {
        const page = await browser.newPage();
        await page.route('**/*', route => {
            const url = new URL(route.request().url());
            if (url.origin !== 'http://graphometry.test') { unexpected.push(url.origin); return route.abort(); }
            if (url.pathname === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>Local graphometry test</title>' });
            if (url.pathname === '/graphometry.mjs') return route.fulfill({ contentType: 'text/javascript', body: wrapper });
            if (url.pathname === '/graphometry.wasm') return route.fulfill({ contentType: 'application/wasm', body: binary });
            unexpected.push(url.pathname); return route.abort();
        });
        await page.goto('http://graphometry.test/');
        const result = await page.evaluate(async () => {
            const { createGraphometry } = await import('/graphometry.mjs');
            const reader = await createGraphometry(await (await fetch('/graphometry.wasm')).arrayBuffer());
            const inkml = '<ink xmlns="http://www.w3.org/2003/InkML"><traceFormat><channel name="X"/><channel name="Y"/><channel name="T" units="ms"/></traceFormat><trace xml:id="t0">0 0 0, 3 4 1000, 6 4 3000</trace></ink>';
            const unverified = reader.measure({ inkml, documentId: 'synthetic' });
            const attested = reader.measure({ inkml, documentId: 'synthetic', timeUnit: 'milliseconds' });
            const metric = report => report.strokes[0].measurements.find(m => m.metric_id === 'stroke.mean_velocity');
            return { unverified: metric(unverified), attested: metric(attested), unit: attested.source.time_unit };
        });
        assert.equal(result.unverified.status, 'unavailable');
        assert.equal(result.unverified.value, null);
        assert.equal(result.attested.status, 'estimated');
        assert.equal(result.attested.unit, 'source_unit/s');
        assert.ok(Math.abs(result.attested.value - 8 / 3) < 1e-12);
        assert.equal(result.unit, 'milliseconds');
        assert.deepEqual(unexpected, []);
        console.log('Graphometry Chromium: local Wasm, explicit clock and no external requests passed');
    } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
