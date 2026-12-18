import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const [dir, native] = process.argv.slice(2);
const { createSchoolReplay } = await import(pathToFileURL(join(dir, 'school-replay.mjs')));
const module = await WebAssembly.compile(readFileSync(join(dir, 'school-replay.wasm')));
assert.deepEqual(WebAssembly.Module.imports(module), []);
const { replay } = await createSchoolReplay(module);
const hand = 'ecole';
const demo = await replay({ hand, text: 'été' });
const { points, characters, inkml } = demo;
const second = await replay({ hand: 'eduscol-2013-b', text: 'été' });
for (const example of [demo, second]) {
    assert.equal(example.inkml, readFileSync(join(native, example.hand + '.inkml'), 'utf8'));
}
const svg = readFileSync(join(native, 'school.svg'), 'utf8');
assert.equal(svg.match(/<animateMotion /g).length, 8);
assert.equal(demo.label, 'School example');
assert.equal(demo.report, null);
assert.ok(inkml.includes('"version":1'));
assert.ok(points instanceof Float64Array);
assert.equal(points.length % 6, 0);
const starts = [];
for (let i = 0; i < points.length; i += 6) {
    assert.ok(points[i + 2] >= 0 && points[i + 2] <= 1);
    if (i) assert.ok(points[i + 3] > points[i - 3]);
    if (points[i + 4] === 0) starts.push(points[i + 5]);
}
assert.deepEqual(starts, [0, 0, 1, 2]);
assert.deepEqual(characters.map(c => c.strokes[1].markTiming), ['word', 'word', 'word']);
assert.deepEqual(characters[0].strokes[0].start, [...points.slice(0, 2)]);
assert.deepEqual(characters[0].strokes[0].arrowTo, [...points.slice(6, 8)]);

const spans = characters.map(({ index, strokes }) => ({
    kind: 'character', chars: { start: index, end: index + 1 }, ink: strokes.map(s => s.model),
}));
const result = {
    version: 1, partial: false, language: 'fr', model: { id: 'synthetic', version: '1' },
    candidates: [{ text: 'été', score: 1, spans }],
};
const paired = await replay({ hand, result, candidate: 0, inkml, placement: { fit: 'ink' } });
assert.ok(paired.report.characters.every(c => c.status === 'compared' && !c.findings.length));
assert.deepEqual(paired.characters[1].sourceSpans, [1]);
const image = { id: 'page', revision: '1', width: 100, height: 50, orientation: 0 };
const region = { polygon: [[0, 0], [100, 0], [100, 50], [0, 50]] };
const photo = { ...result, version: 2, image, candidates: [{ text: 't', score: 1, spans: [
    { ...spans[0], ink: [], regions: [region] },
] }] };
const example = await replay({ hand, result: photo, candidate: 0, placement: { fit: 'regions' } });
assert.equal(example.report, null);
assert.deepEqual(example.spans[example.characters[0].sourceSpans[0]].regions, [region]);
assert.deepEqual(example.image, image);
await assert.rejects(replay({ hand, result }), /candidate/);
await assert.rejects(replay({ hand, result, candidate: 0, inkml: second.inkml }), /exceeds/);
await assert.rejects(replay({ hand, result: { ...result, partial: true }, candidate: 0 }), /final/);
await assert.rejects(replay({ hand, text: 't', placement: { scale: Infinity } }), /finite/);
await assert.rejects(replay({ hand, text: 't', seed: '18446744073709551616' }), /seed/);
assert.deepEqual(await replay({ hand, text: 'été' }), demo);
console.log('School replay passed');
