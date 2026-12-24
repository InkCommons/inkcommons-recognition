// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

import assert from 'node:assert/strict';
import { readFile, mkdtemp, writeFile, rm } from 'node:fs/promises';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { createGraphometry } from './graphometry.mjs';

const wasmPath = process.argv[2];
const nativePath = process.argv[3];
if (!wasmPath || !nativePath) throw Error('usage: node wasm-parity.mjs WASM NATIVE_EXAMPLE');
const xml = `<ink xmlns="http://www.w3.org/2003/InkML"><traceFormat><channel name="X"/><channel name="Y"/><channel name="T" units="ms"/></traceFormat><trace xml:id="t0">0 0 0, 3 4 1000, 6 4 3000</trace></ink>`;
const reader = await createGraphometry(await readFile(wasmPath));
const tmp = await mkdtemp(join('target', 'graphometry-parity-'));
try {
    const path = join(tmp, 'synthetic.inkml');
    await writeFile(path, xml);
    for (const [timeUnit, args] of [[undefined, []], ['milliseconds', ['--assume-ms']]]) {
        const native = spawnSync(nativePath, [path, 'synthetic', ...args], { encoding: 'utf8' });
        assert.equal(native.status, 0, native.stderr);
        const expected = JSON.parse(native.stdout);
        const actual = reader.measure({ inkml: xml, documentId: 'synthetic', timeUnit });
        assert.deepEqual(actual, expected);
        const velocity = actual.strokes[0].measurements.find(m => m.metric_id === 'stroke.mean_velocity');
        assert.equal(velocity.status, timeUnit ? 'estimated' : 'unavailable');
    }
    assert.throws(() => reader.measure({ inkml: '<bad/>', documentId: 'synthetic' }));
    const malformed = '<ink xmlns="http://www.w3.org/2003/InkML"><trace>private_marker 4</trace></ink>';
    assert.throws(() => reader.measure({ inkml: malformed, documentId: 'synthetic' }), error => !error.message.includes('private_marker'));
    assert.throws(() => reader.measure({ inkml: xml, documentId: 'synthetic', timeUnit: 'minutes' }));
    assert.throws(() => reader.measure({ inkml: 'x'.repeat(4 * 1024 * 1024 + 1), documentId: 'synthetic' }), /large/i);
    console.log('Graphometry Wasm: native parity, explicit clock and input failures passed');
} finally { await rm(tmp, { recursive: true, force: true }); }
