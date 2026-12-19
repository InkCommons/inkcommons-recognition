// Checks the page's pure ink geometry, taken from the shipped app.js:
// pressure modulates the base width by at most ±40 % over the ink's own
// pressure range, and neighbouring line boxes never share a band.
// Usage: node crates/inbox/js/ink-geometry-test.mjs
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const source = readFileSync(new URL('../assets/app.js', import.meta.url), 'utf8');
const take = (start) => {
  const i = source.indexOf(start);
  assert.ok(i >= 0, `app.js has ${start}`);
  const end = source.indexOf('\n}\n', i);
  return source.slice(i, start.startsWith('const ') ? source.indexOf(';\n', i) + 2 : end + 3);
};
const code = [
  take('const num = '), take('const PRESSURE_SPAN = '), take('function pressureScale('), take('function displayBoxes('),
].join('\n');
const { pressureScale, displayBoxes } = new Function(`${code}\nreturn { pressureScale, displayBoxes };`)();

const ink = values => ({ strokes: [values.map((p, i) => [i, 0, i, p])] });
const close = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} ≈ ${b}`);

// A pen tablet whose pressure never passes 0.7 still spans the whole ±40 %.
const tablet = pressureScale(ink(Array.from({ length: 101 }, (_, i) => 0.1 + 0.6 * (i / 100))));
close(tablet(0.1), 0.6);
close(tablet(0.7), 1.4);
close(tablet(0.4), 1.0);
for (const v of [0, 0.05, 0.3, 0.69, 1, 2]) {
  const f = tablet(v);
  assert.ok(f >= 0.6 && f <= 1.4, `factor ${f} for ${v}`);
}
// Mouse (no pressure), a constant pressure, or a missing value: base width.
assert.equal(pressureScale(ink([null, null, null]))(0.5), 1);
assert.equal(pressureScale(ink([0.5, 0.5, 0.5, 0.5]))(0.5), 1);
assert.equal(tablet(null), 1);

// Two close lines: the first's descenders reach into the second's box.
const lines = [
  { box: [10, 10, 200, 60], strokes: [0, 1] },
  { box: [12, 50, 190, 100], strokes: [2, 3] },
  { box: [10, 130, 180, 170], strokes: [4] },
];
const boxes = displayBoxes(lines, 2);
assert.equal(boxes.length, 3);
assert.equal(boxes[0][3], boxes[1][1], 'the overlap is split at one boundary');
close(boxes[0][3], (62 + 48) / 2);
for (let i = 0; i + 1 < boxes.length; i++) assert.ok(boxes[i][3] <= boxes[i + 1][1], `boxes ${i} and ${i + 1} do not overlap`);
assert.deepEqual(boxes[2], [8, 128, 182, 172], 'a separate line keeps its padded bounds');
assert.equal(displayBoxes([{ box: null }], 2)[0], null);

console.log('ink geometry: ok');
