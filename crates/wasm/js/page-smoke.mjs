// Native and Wasm page layouts with host overrides agree (#324).
// Usage: cargo run -p inkcommons-wasm --example page_smoke | node page-smoke.mjs PROBE.wasm
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]));
const api = instance.exports;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

function call(name, request) {
    const bytes = encoder.encode(JSON.stringify(request));
    const ptr = api.reserve(bytes.length);
    if (!ptr) throw new Error('allocation failed');
    new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
    const status = api[name]();
    const text = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr(), api.output_len()));
    return status ? { error: text } : JSON.parse(text);
}

const cases = readFileSync(0, 'utf8').trim().split('\n').map(line => JSON.parse(line));
const plain = cases.find(c => c.label === 'plain');
for (const { label, request, expected } of cases) {
    assert.deepEqual(call('analyze_page', request), expected, label);
    if (label !== 'plain') assert.notDeepEqual(expected, plain.expected, label);
}
// Without IDs the probe gives the plain analysis; overrides need IDs.
assert.deepEqual(call('analyze_page', { flat: plain.request.flat }), plain.expected);
assert.match(call('analyze_page', { ...cases[1].request, ids: undefined }).error, /IDs/);
assert.match(call('analyze_page', { ...plain.request, ids: [1] }).error, /one ID per stroke/);
assert.ok(call('analyze_page', { ...plain.request, overrides: [{ op: 'swap', a: 1 }] }).error);
console.log(`page overrides: ${cases.length} native/Wasm layouts agree`);
