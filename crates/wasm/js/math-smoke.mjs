// Maths module: native Rust and Wasm agree on a seeded model (M8.10).
// Usage: cargo run -p inkcommons-wasm --example math_smoke | node math-smoke.mjs DIR
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { compareMath } from './math-parity.mjs';

const dir = process.argv[2];
const { createMathRecognizer } = await import(pathToFileURL(dir + '/math.mjs'));
const wasm = readFileSync(dir + '/math.wasm');
const module = new WebAssembly.Module(wasm);
assert.deepEqual(WebAssembly.Module.imports(module), []);
const fixture = JSON.parse(readFileSync(0));
const files = {
    pairs: Uint8Array.from(fixture.pairs), pairsAlphabet: Buffer.from(fixture.pairsAlphabet),
    context: Uint8Array.from(fixture.context), contextAlphabet: Buffer.from(fixture.contextAlphabet),
    model: fixture.model,
};

let delta = 0;
const compare = (actual, expected) => { delta = Math.max(delta, compareMath(actual, expected)); };

const reader = await createMathRecognizer(module, files);
const strokes = s => s.map(stroke => stroke.map(([x, y]) => ({ x, y })));
const region = strokes(fixture.region);
const page = strokes(fixture.page);
const original = structuredClone({ region, page });
compare(await reader.recognize(region, { maxCandidates: 1 }), fixture.one);
compare(await reader.recognize(region), fixture.five);
compare(await reader.recognizeFlat({
    x: new Float32Array(fixture.region.flat().map(p => p[0])),
    y: fixture.region.flat().map(p => p[1]),
    offsets: [0, ...fixture.region.map((_, i) => fixture.region.slice(0, i + 1).flat().length)],
}, { maxCandidates: 5 }), fixture.five);
compare(await reader.recognizePage(page, { maxCandidates: 1 }), fixture.pageOne);
compare(await reader.recognizePage(page, { maxCandidates: 5 }), fixture.pageFive);
assert.deepEqual({ region, page }, original);
assert.ok(fixture.five.candidates.length > 1);
assert.deepEqual(fixture.pageOne.math.map(m => m.strokes), fixture.pageOne.layout.math);
assert.equal(reader.memoryBytes % 65536, 0);

// Errors reject without breaking the instance.
for (const maxCandidates of [0, 17, 1.5]) {
    await assert.rejects(reader.recognize(region, { maxCandidates }), /maxCandidates/);
}
await assert.rejects(reader.recognize([]), /no points/);
await assert.rejects(reader.recognize([[]]), /no point/);
await assert.rejects(reader.recognize([[{ x: 0, y: NaN }]]), /finite/);
await assert.rejects(reader.recognize(region, { ruling: { origin: [0, 0], slope: 0, spacing: 10 } }), /pages only/);
await assert.rejects(reader.recognize(region, { signal: AbortSignal.abort() }), { name: 'AbortError' });
await assert.rejects(reader.recognizePage(page, { ruling: { origin: [0], slope: 0, spacing: 1 } }), /ruling/);
compare(await reader.recognize(strokes(fixture.braced), { systems: true }), fixture.bracedReply);
await assert.rejects(reader.recognizePage(page, { systems: true }), /recognize only/);
await assert.rejects(reader.recognize(region, { systems: 1 }), /systems must be a boolean/);
assert.deepEqual((await reader.recognizePage([])).math, []);
compare(await reader.recognize(region), fixture.five);
for (const bad of [
    { pairs: Buffer.of(0) }, { pairsAlphabet: Buffer.from('a\n') }, { context: files.pairs },
    { contextAlphabet: Buffer.from('x\n') }, { model: { id: '', version: '1' } },
]) await assert.rejects(createMathRecognizer(module, { ...files, ...bad }));

// With a LaTeX prior (M8.11c): rescored readings match native Rust, and
// `prior: false` reads as without one.
assert.equal(reader.priorWeight, null);
const prior = Buffer.from(fixture.prior);
const rescored = await createMathRecognizer(module, { ...files, prior, priorWeight: fixture.priorWeight });
assert.equal(rescored.priorWeight, fixture.priorWeight);
compare(await rescored.recognize(region), fixture.fivePrior);
compare(await rescored.recognizePage(page, { maxCandidates: 5 }), fixture.pagePrior);
compare(await rescored.recognize(region, { prior: false }), fixture.five);
assert.notDeepEqual(fixture.fivePrior.candidates.map(c => c.latex), fixture.five.candidates.map(c => c.latex));
await assert.rejects(rescored.recognize(region, { prior: 1 }), /prior must be a boolean/);
for (const bad of [
    { prior }, { priorWeight: 0.25 }, { prior: new Uint8Array(), priorWeight: 0.25 },
    { prior, priorWeight: 0 }, { prior, priorWeight: 17 }, { prior, priorWeight: NaN },
    { prior: Buffer.from('not a prior\n'), priorWeight: 0.25 },
]) await assert.rejects(createMathRecognizer(module, { ...files, ...bad }));
console.log(`maths module matches native Rust (maximum score error ${delta.toExponential(2)})`);
