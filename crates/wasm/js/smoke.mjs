import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { compare } from './parity.mjs';
import { testAdapters, testRebuild } from './writer.mjs';
import { testCollection } from './collection-test.mjs';
import { testDebug } from './debug-test.mjs';
import { testSessions, testHandles, testMemory, testDebounce } from './incremental.mjs';
import { testTta } from './tta-test.mjs';

const dir = process.argv[2];
const { createRecognizer, debouncePreview } = await import(pathToFileURL(dir + '/recognizer.mjs'));
const persistence = await import(pathToFileURL(dir + '/persistence.mjs'));
const wasm = readFileSync(dir + '/recognizer.wasm');
const module = new WebAssembly.Module(wasm);
assert.deepEqual(WebAssembly.Module.imports(module), []);
const {
    xml, weights, alphabet, beam, greedy, lm, tuned, custom, marks, outputs, debug, mathLm, math, tta,
} = JSON.parse(readFileSync(0));
const files = { weights: Uint8Array.from(weights), alphabet: Buffer.from(alphabet) };
const reader = await createRecognizer(wasm, files);
await testCollection(await import(pathToFileURL(dir + '/collection.mjs')), reader);
const flat = {
    x: new Float32Array([0, 0, 1, 1]), y: [0, 1, 1, 0],
    offsets: new Uint32Array([0, 3, 4]), t: [0, 1, 2, 4], pressure: [0.2, null, 0.7, 0.5],
};
const strokes = [[{ x: 0, y: 0, t: 0 }, { x: 0, y: 1 }, { x: 1, y: 1, pressure: 0.7 }], [{ x: 1, y: 0 }]];
const original = structuredClone({ flat, strokes });
const result = await reader.recognize(strokes, { onPartial: assert.fail });
assert.ok(beam.candidates.length > 1);
let delta = compare(result, beam);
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

// Delayed marks: native and Wasm agree in every order; strokes is the default.
const late = marks.strokes.map(s => s.map(([x, y]) => ({ x, y })));
for (const [markOrder, expected] of [['off', marks.off], ['strokes', marks.default], ['split', marks.split]]) {
    delta = Math.max(delta, compare(await reader.recognize(late, { markOrder }), expected));
}
delta = Math.max(delta, compare(await reader.recognize(late), marks.default));
assert.notDeepEqual(marks.off, marks.default);

// Multi-line: one line reads as recognize; two stacked copies give two lines
// with page stroke indices, and the text joins them with a newline.
const single = await reader.recognizeMultiline(late);
assert.equal(single.version, 1);
assert.equal(single.lines.length, 1);
assert.deepEqual(single.lines[0].strokes, late.map((_, i) => i));
assert.deepEqual(single.lines[0].result, await reader.recognize(late));
const ys = late.flat().map(p => p.y);
const lower = late.map(s => s.map(p => ({ x: p.x, y: p.y + 3 * (Math.max(...ys) - Math.min(...ys)) })));
const two = await reader.recognizeMultiline([...late, ...lower]);
assert.deepEqual(two.lines.map(l => l.strokes), [late.map((_, i) => i), lower.map((_, i) => late.length + i)]);
assert.ok(two.lines[0].box[3] < two.lines[1].box[1]);
assert.equal(two.text, two.lines.map(l => l.result.candidates[0]?.text ?? '').join('\n'));
assert.equal(two.lines[1].result.candidates[0].text, single.lines[0].result.candidates[0].text);
await assert.rejects(reader.recognizeMultiline(late, { signal: AbortSignal.abort() }), { name: 'AbortError' });
await assert.rejects(reader.recognize(late, { markOrder: 'on' }), /markOrder/);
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

const scoring = await createRecognizer(module, { ...files, lm: Buffer.from(lm) });
const writer = await scoring.createAdapter();
const preview = { beamWidth: 4, lmOrder: 4, lmWeight: 0.35, wordBonus: 1.5, charBonus: 1 };
const override = { beamWidth: 2, lmOrder: 1, lmWeight: 0.65, wordBonus: -0.5, charBonus: -0.25 };
for (const [options, expected] of [[{}, tuned], [preview, tuned], [override, custom]]) {
    const batch = await scoring.recognize(strokes, options);
    delta = Math.max(delta, compare(batch, expected));
    assert.deepEqual(await scoring.recognizeInkML(xml, options), batch);
    assert.deepEqual(await writer.recognizeFlat(flat, options), batch);
    const settings = { ...options };
    const line = await scoring.createSession(settings);
    settings.wordBonus = -100;
    for (const stroke of strokes) {
        await line.addStroke({ x: stroke.map(p => p.x), y: stroke.map(p => p.y) });
    }
    assert.deepEqual(await line.preview(), { ...greedy, partial: true });
    assert.deepEqual(await line.finish(), batch);
}
assert.deepEqual((await scoring.recognize(strokes, { wordBonus: -100 })).candidates, []);
assert.deepEqual(await scoring.recognize(strokes, { lmWeight: 0, wordBonus: 0, charBonus: 0 }),
    await reader.recognize(strokes, { beamWidth: 4 }));
for (const bad of [
    { beamWidth: 0 }, { beamWidth: 1 }, { beamWidth: 257 }, { beamWidth: 2.5 },
    { lmOrder: 0 }, { lmOrder: 7 }, { lmOrder: 1.5 }, { lmWeight: -1 }, { lmWeight: null },
    { lmWeight: 1e100 }, { maxCandidates: NaN }, { beamWidth: -2 },
    { wordBonus: NaN }, { wordBonus: 1e100 }, { charBonus: Infinity }, { charBonus: '1' },
]) {
    await assert.rejects(scoring.recognize(strokes, bad));
    await assert.rejects(scoring.createSession(bad));
    await assert.rejects(writer.recognizeInkML(xml, bad));
}

// Output types: native and Wasm agree, the type is recorded without being
// serialised, and types without words ignore a loaded lexicon and LM.
const { OUTPUT_TYPES } = await import(pathToFileURL(dir + '/recognizer.mjs'));
assert.deepEqual([...OUTPUT_TYPES].sort(), Object.keys(outputs).sort());
assert.equal(result.outputType, 'auto');
assert.deepEqual(JSON.parse(JSON.stringify(result)), { ...result });
for (const outputType of OUTPUT_TYPES) {
    const read = await reader.recognize(strokes, { outputType });
    delta = Math.max(delta, compare(read, outputs[outputType].beam));
    assert.equal(read.outputType, outputType);
    assert.ok(!Object.keys(read).includes('outputType'));
    assert.deepEqual(await reader.recognize(strokes, { outputType, greedy: true }), outputs[outputType].greedy);
    const session = await reader.createSession({ outputType });
    for (const stroke of strokes) {
        await session.addStroke({ x: stroke.map(p => p.x), y: stroke.map(p => p.y) });
    }
    const preview = await session.preview();
    assert.equal(preview.outputType, outputType);
    assert.deepEqual(preview, { ...outputs[outputType].greedy, partial: true });
    assert.deepEqual(await session.finish(), read);
    if (outputType !== 'auto' && outputType !== 'text') {
        // The LM and lexicon are dropped, with their defaults and options.
        assert.deepEqual(await scoring.recognize(strokes, { outputType }), read);
        assert.deepEqual(await scoring.recognize(strokes, { outputType, greedy: true }),
            outputs[outputType].greedy);
        await assert.rejects(scoring.recognize(strokes, { outputType, lmWeight: 1 }), /LM/);
    }
}
assert.deepEqual(outputs.auto.beam, beam);
assert.ok(outputs.auto.beam.candidates.some(c => c.text.includes('é')));
assert.ok(outputs.number.beam.candidates.length === 0);
for (const bad of ['Number', 'digits', '', 1]) {
    await assert.rejects(reader.recognize(strokes, { outputType: bad }), /outputType/);
    await assert.rejects(reader.createSession({ outputType: bad }), /outputType/);
}

// The maths LM (ADR 0032): inline-math and alphanumeric use it, number and
// the types with words do not, and it loads next to the prose LM.
const mathFiles = { ...files, mathLm: Buffer.from(mathLm) };
const maths = await createRecognizer(module, mathFiles);
const both = await createRecognizer(module, { ...mathFiles, lm: Buffer.from(lm) });
for (const outputType of OUTPUT_TYPES) {
    const plain = await reader.recognize(strokes, { outputType });
    const read = await maths.recognize(strokes, { outputType });
    if (outputType in math) {
        delta = Math.max(delta, compare(read, math[outputType]));
        assert.notDeepEqual(read, plain);
        assert.deepEqual(await both.recognize(strokes, { outputType }), read);
        await assert.rejects(maths.recognize(strokes, { outputType, greedy: true }), /greedy/);
        // Zero weight and bonuses give the reading without an LM.
        assert.deepEqual(await maths.recognize(strokes, { outputType, lmWeight: 0, charBonus: 0 }), plain);
        const session = await maths.createSession({ outputType });
        for (const stroke of strokes) {
            await session.addStroke({ x: stroke.map(p => p.x), y: stroke.map(p => p.y) });
        }
        assert.deepEqual(await session.finish(), read);
    } else {
        assert.deepEqual(read, plain);
        assert.deepEqual(await both.recognize(strokes, { outputType }),
            await scoring.recognize(strokes, { outputType }));
    }
}
assert.deepEqual(Object.keys(math).sort(), ['alphanumeric', 'inline-math']);
await assert.rejects(maths.recognize(strokes, { outputType: 'number', lmWeight: 1 }), /LM/);
await assert.rejects(maths.recognize(strokes, { lmOrder: 4 }), /LM/);
await assert.rejects(maths.recognize(strokes, { outputType: 'inline-math', lmOrder: 7 }), /lmOrder/);
await assert.rejects(createRecognizer(module, { ...files, mathLm: Buffer.from('bad') }));
await assert.rejects(createRecognizer(module, { ...files, mathLm: new Uint8Array() }), /nonempty/);
delta = Math.max(delta, await testDebug(reader, scoring, writer, strokes, late, debug));
delta = Math.max(delta, await testTta(reader, scoring, strokes, late, tta));
writer.dispose();
await assert.rejects(reader.createSession({ lmOrder: 4 }), /LM/);
await assert.rejects(reader.recognize(strokes, { lmWeight: 1 }), /LM/);
await assert.rejects(reader.createSession({ greedy: true, beamWidth: 4 }), /greedy/);
await assert.rejects(reader.recognize(strokes, { greedy: true, charBonus: 1 }), /greedy/);

const lexicon = Buffer.from('é\r\na\n');
const dictionary = await createRecognizer(module, { ...files, lexicon });
assert.deepEqual((await dictionary.recognize(strokes)).candidates.map(c => c.text), ['a', 'é']);
const constrained = await createRecognizer(module, {
    ...files, lexicon, lm: Buffer.from('inkcommons-char-lm-v1\t-10\n0\té\n'),
});
const words = (await constrained.recognize(strokes)).candidates.map(c => c.text);
assert.deepEqual(words, ['é', 'a']);
await assert.rejects(constrained.recognize(strokes, { greedy: true }), /greedy/);

testDebounce(debouncePreview);
testHandles(module, files);
await testSessions(reader, constrained);
await testAdapters(reader, constrained, { strokes, flat, xml, weights }, persistence);
await testRebuild(reader, { strokes, flat, xml });
assert.deepEqual({ flat, strokes }, original);
await testMemory(reader);

// Force growth and verify the host neither reuses a detached view nor reads truth.
const before = reader.memoryBytes;
const annotation = '<annotation type="truth">' + 'x'.repeat(before) + '</annotation>';
assert.deepEqual(await reader.recognizeInkML(xml.replace('<ink>', '<ink>' + annotation)), result);
assert.ok(reader.memoryBytes > before);
assert.deepEqual(await reader.recognize(strokes), result);
console.log('Wasm/native recognition passed, maximum absolute score error', delta);
