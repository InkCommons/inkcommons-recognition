// Asynchronous page host (#325): the Wasm page probe runs in a worker, the
// host sends edits without waiting, replies come back delayed and out of
// order, and the host shows only replies of its latest revision. The shown
// final equals native batch recognition of the whole page.
//
// page_replay emit small FIXTURE.json 1
// node page-host-test.mjs PROBE.wasm FIXTURE.json
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';
import { compare } from './parity.mjs';

if (!isMainThread) {
    const { binary, weights, alphabet } = workerData;
    const { instance } = await WebAssembly.instantiate(binary);
    const api = instance.exports;
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();
    const send = data => {
        const ptr = api.reserve(data.length);
        new Uint8Array(api.memory.buffer, ptr, data.length).set(data);
    };
    const call = (name, request) => {
        send(encoder.encode(JSON.stringify(request)));
        const status = api[name]();
        const text = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr(), api.output_len()));
        return status ? { error: text } : { value: text ? JSON.parse(text) : null };
    };
    const names = encoder.encode(alphabet);
    send(new Uint8Array([...weights, ...names]));
    if (api.load(weights.length, names.length, 0, 0)) throw new Error('model load failed');
    parentPort.on('message', ({ id, name, request }) => parentPort.postMessage({ id, ...call(name, request) }));
} else {
    const [wasm, fixturePath] = process.argv.slice(2);
    const fixture = JSON.parse(readFileSync(fixturePath, 'utf8'));
    const page = fixture.pages[0];
    const worker = new Worker(new URL(import.meta.url), {
        workerData: {
            binary: readFileSync(wasm),
            weights: Uint8Array.from(fixture.weights.match(/../g), h => parseInt(h, 16)),
            alphabet: fixture.alphabet,
        },
    });
    // Seeded transport delays, so older replies can overtake newer ones.
    let seed = 325;
    const delay = () => {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        return seed % 7;
    };
    let next = 0;
    const pending = new Map();
    worker.on('message', reply => {
        setTimeout(() => {
            pending.get(reply.id)(reply);
            pending.delete(reply.id);
        }, delay());
    });
    const rpc = (name, request) => new Promise(resolve => {
        pending.set(++next, resolve);
        worker.postMessage({ id: next, name, request });
    });

    class PageHost {
        revision = 0;
        shown = { preview: null, final: null };
        stale = 0;
        order = [];
        edit(strokes) {
            const revision = ++this.revision;
            const flat = { x: [], y: [], t: [], pressure: [], offsets: [0] };
            for (const s of strokes) {
                flat.x.push(...s.x);
                flat.y.push(...s.y);
                flat.t.push(...s.t);
                flat.pressure.push(...s.pressure);
                flat.offsets.push(flat.x.length);
            }
            const request = { revision, flat, ids: page.ids.slice(0, strokes.length), ruling: page.ruling };
            const receive = kind => reply => {
                // Superseded while in transit, or rejected by Rust as stale.
                if (revision !== this.revision || reply.error) {
                    this.stale++;
                    if (reply.error) assert.match(reply.error, /stale page revision/);
                    return;
                }
                this.order.push(revision);
                this.shown[kind] = { revision, value: reply.value };
            };
            return Promise.all([
                rpc('page_preview', request).then(receive('preview')),
                rpc('page_update', request).then(receive('final')),
            ]);
        }
    }

    assert.equal((await rpc('page_open', { languages: page.languages })).error, undefined);
    const host = new PageHost();
    const strokes = page.strokes;
    const inFlight = [];
    // Bursts of edits without waiting, then one wait, as a fast writer.
    for (let n = 1; n <= strokes.length; n++) {
        inFlight.push(host.edit(strokes.slice(0, n)));
        if (n % 4 === 0) await Promise.all(inFlight.splice(0));
    }
    await Promise.all(inFlight);
    assert.ok(host.stale > 0, 'some replies were superseded');
    assert.ok(host.order.every((r, i) => i === 0 || r >= host.order[i - 1]), 'never shows an older revision');
    const last = strokes.length;
    assert.equal(host.shown.final.revision, last);
    const expected = page.finals[last - 1];
    assert.deepEqual(host.shown.final.value.layout, expected.layout);
    host.shown.final.value.results.forEach((r, i) => compare(r, expected.results[i]));
    assert.ok(host.shown.final.value.results.every(r => !r.partial));

    // The worker itself rejects a revision older than its last final.
    const old = await rpc('page_update', { revision: last - 1, flat: { x: [], y: [], offsets: [0] }, ids: [] });
    assert.match(old.error, /stale page revision/);
    await worker.terminate();
    console.log(`page host: ${last} edits, ${host.stale} stale replies discarded, final equals batch`);
}
