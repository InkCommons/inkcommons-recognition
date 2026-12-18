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

// Settings. Omitted fields resolve to the preset, without changing the InkML.
const writer = { handedness: 'right', position: 'below', crossbar: 'auto', paperRotation: 0, penAngle: 0 };
assert.deepEqual(demo.settings, { marks: { accents: 'word', dots: 'word', tBars: 'word' }, writer });
assert.deepEqual(second.settings.marks, { accents: 'word', dots: 'word', tBars: 'word' });
assert.equal(demo.gripAngle, 45);
assert.ok(!inkml.includes('inkcommons-gesture-settings'));
const traceStarts = ({ points }) => {
    const out = [];
    for (let i = 0; i < points.length; i += 6) if (points[i + 4] === 0) out.push(points[i + 5]);
    return out;
};
assert.deepEqual(traceStarts(await replay({ hand, text: 'il' })), [0, 0]);
const early = await replay({ hand, text: 'il', marks: { dots: 'letter' } });
assert.deepEqual(traceStarts(early), [0, 0, 1]);
assert.equal(early.settings.marks.dots, 'letter');
assert.ok(early.inkml.includes('<annotation type="inkcommons-gesture-settings" encoding="application/json">'));
const bar = async request => {
    const { characters } = await replay({ hand, text: 't', ...request });
    const { start, arrowTo } = characters[0].strokes[1];
    return Math.sign(arrowTo[0] - start[0]);
};
assert.equal(await bar({}), 1);
// The same gesture for both hands, unless a direction is chosen.
assert.equal(await bar({ writer: { handedness: 'left' } }), 1);
assert.equal(await bar({ writer: { handedness: 'left', crossbar: 'right-to-left' } }), -1);
const gaucher = await replay({ hand, text: 't', writer: { handedness: 'left' } });
assert.equal(gaucher.gripAngle, 135);
assert.deepEqual(gaucher.settings.writer, { ...writer, handedness: 'left' });
const lefty = await replay({ hand, text: 't', writer: { handedness: 'left', crossbar: 'right-to-left' } });
// The paired report accepts a right-to-left bar unless a direction is chosen.
const leftSpans = lefty.characters.map(({ index, strokes }) => ({
    kind: 'character', chars: { start: index, end: index + 1 }, ink: strokes.map(s => s.model),
}));
const leftResult = { ...result, candidates: [{ text: 't', score: 1, spans: leftSpans }] };
const quiet = await replay({ hand, result: leftResult, candidate: 0, inkml: lefty.inkml });
assert.equal(quiet.report.version, 3);
assert.ok(quiet.report.characters.every(c => c.status === 'compared' && !c.findings.length));
const strict = await replay({
    hand, result: leftResult, candidate: 0, inkml: lefty.inkml, writer: { crossbar: 'left-to-right' },
});
assert.deepEqual(strict.report.characters[0].findings.map(f => f.kind), ['strokeDirection']);
assert.equal(strict.report.settings.writer.crossbar, 'left-to-right');
assert.deepEqual((await replay({ hand, text: 'été', marks: null, writer: null })).inkml, inkml);
await assert.rejects(replay({ hand, text: 't', writer: { hand: 'left' } }), /unknown field/);
await assert.rejects(replay({ hand, text: 't', marks: { dots: 'later' } }), /unknown variant/);
await assert.rejects(replay({ hand, text: 't', writer: { paperRotation: 120 } }), /invalid Cursive hand settings/);
console.log('School replay passed');
