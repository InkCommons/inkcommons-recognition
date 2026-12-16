import { readFileSync, writeFileSync } from 'node:fs';
import { hrtime } from 'node:process';
import { pathToFileURL } from 'node:url';
import assert from 'node:assert/strict';

const [wasm, glue, path, warmup, count] = process.argv.slice(2);
const bytes = readFileSync(wasm);
const mod = new WebAssembly.Module(bytes);
let api;
if (glue === '-') {
    assert.deepEqual(WebAssembly.Module.imports(mod), []);
    api = new WebAssembly.Instance(mod).exports;
} else {
    const { initSync } = await import(pathToFileURL(glue));
    api = initSync({ module: mod });
}
const weights = readFileSync(path);
const offset = api.reserve_weights(weights.length);
new Uint8Array(api.memory.buffer, offset, weights.length).set(weights);

const logits = api.verify();
if (warmup === "dump") {
    const ptr = api.dump();
    writeFileSync(count, new Uint8Array(api.memory.buffer, ptr, api.logit_count() * 4));
    process.exit(0);
}
const tokens = api.run();
for (let i = 0; i < Number(warmup); i++) assert.equal(api.run(), tokens);
const samples = [];
for (let i = 0; i < Number(count); i++) {
    const start = hrtime.bigint();
    const result = api.run();
    samples.push(Number(hrtime.bigint() - start));
    assert.equal(result, tokens);
}
samples.sort((a, b) => a - b);
const hex = n => (n >>> 0).toString(16).padStart(8, '0');
console.log(hex(logits), hex(tokens),
    'median_ns=' + samples[Math.floor(samples.length / 2)],
    'p90_ns=' + samples[Math.floor(samples.length * 0.9)],
    'linear_bytes=' + api.memory.buffer.byteLength, 'wasm_bytes=' + bytes.length);
