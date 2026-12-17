import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { compare } from './parity.mjs';
import { testAdapters } from './writer.mjs';
import { testSessions, testHandles, testMemory, testDebounce } from './incremental.mjs';

const dir = process.argv[2];
const { createRecognizer, debouncePreview } = await import(pathToFileURL(dir + '/recognizer.mjs'));
const persistence = await import(pathToFileURL(dir + '/persistence.mjs'));
const wasm = readFileSync(dir + '/recognizer.wasm');
const module = new WebAssembly.Module(wasm);
assert.deepEqual(WebAssembly.Module.imports(module), []);
const { xml, weights, alphabet, beam, greedy } = JSON.parse(readFileSync(0));
const files = { weights: Uint8Array.from(weights), alphabet: Buffer.from(alphabet) };
const reader = await createRecognizer(wasm, files);
const flat = {
    x: new Float32Array([0, 0, 1, 1]), y: [0, 1, 1, 0],
    offsets: new Uint32Array([0, 3, 4]), t: [0, 1, 2, 4], pressure: [0.2, null, 0.7, 0.5],
};
const strokes = [[{ x: 0, y: 0, t: 0 }, { x: 0, y: 1 }, { x: 1, y: 1, pressure: 0.7 }], [{ x: 1, y: 0 }]];
const original = structuredClone({ flat, strokes });
const result = await reader.recognize(strokes, { onPartial: assert.fail });
assert.ok(beam.candidates.length > 1);
const delta = compare(result, beam);
assert.deepEqual(await reader.recognizeInkML(xml), result);
assert.deepEqual(await reader.recognizeFlat(flat), result);
assert.deepEqual(await reader.recognize(strokes, { greedy: true }), greedy);
assert.deepEqual({ flat, strokes }, original);
const one = await reader.recognizeInkML(xml, { languages: ['de', 'EN'], maxCandidates: 1 });
assert.deepEqual(one, { ...beam, language: 'EN', candidates: [{ ...beam.candidates[0], score: 1 }] });
assert.deepEqual((await reader.recognizeFlat(flat, { maxCandidates: 0 })).candidates, []);
const shifted = await reader.recognize([[], ...strokes]);
for (const c of shifted.candidates) {
    for (const span of c.spans) for (const range of span.ink) range.stroke--;
}
assert.deepEqual(shifted, result);

await assert.rejects(reader.recognize(strokes, { signal: AbortSignal.abort() }), { name: 'AbortError' });
await assert.rejects(reader.recognize(strokes, { languages: ['es'] }), /language/);
await assert.rejects(reader.recognize(strokes, { maxCandidates: -1 }));
await assert.rejects(reader.recognize([]), /no points/);
await assert.rejects(reader.recognizeInkML('<ink>'), /XML/);
for (const bad of [
    { offsets: [] }, { offsets: [1, 4] }, { offsets: [0, 3] }, { offsets: [0, 5, 4] },
    { offsets: [0, 1.5, 4] }, { t: [1] }, { pressure: [0, 1, NaN, 0] },
    { x: [0, 1, 2, Infinity] }, { y: [0] },
]) await assert.rejects(reader.recognizeFlat({ ...flat, ...bad }));
for (const bad of [
    { weights: Buffer.of(0) }, { alphabet: Buffer.from('bad') },
    { lm: Buffer.from('bad') }, { lexicon: Buffer.from('two words') },
]) await assert.rejects(createRecognizer(module, { ...files, ...bad }));

const lexicon = Buffer.from('é\r\na\n');
const lm = Buffer.from('inkcommons-char-lm-v1\t-10\n0\té\n');
const dictionary = await createRecognizer(module, { ...files, lexicon });
assert.deepEqual((await dictionary.recognize(strokes)).candidates.map(c => c.text), ['a', 'é']);
const constrained = await createRecognizer(module, { ...files, lexicon, lm });
const words = (await constrained.recognize(strokes)).candidates.map(c => c.text);
assert.deepEqual(words, ['é', 'a']);
await assert.rejects(constrained.recognize(strokes, { greedy: true }), /greedy/);

testDebounce(debouncePreview);
testHandles(module, files);
await testSessions(reader, constrained);
await testAdapters(reader, constrained, { strokes, flat, xml, weights }, persistence);
assert.deepEqual({ flat, strokes }, original);
await testMemory(reader);

// Force growth and verify the host neither reuses a detached view nor reads truth.
const before = reader.memoryBytes;
const annotation = '<annotation type="truth">' + 'x'.repeat(before) + '</annotation>';
assert.deepEqual(await reader.recognizeInkML(xml.replace('<ink>', '<ink>' + annotation)), result);
assert.ok(reader.memoryBytes > before);
assert.deepEqual(await reader.recognize(strokes), result);
console.log('Wasm/native recognition passed, maximum absolute score error', delta);
