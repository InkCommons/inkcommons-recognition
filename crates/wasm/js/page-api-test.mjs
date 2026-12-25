// Page API of the packaged module (ADR 0050): analyzePage and openPage of
// recognizer.mjs replay a synthetic page stroke by stroke and must match
// native Rust on every preview and final reading.
//
// page_replay emit small FIXTURE.json 1
// node page-api-test.mjs PACKAGE_DIR FIXTURE.json
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compare } from './parity.mjs';

const [dir, fixturePath] = process.argv.slice(2);
const { createRecognizer } = await import(pathToFileURL(join(dir, 'recognizer.mjs')));
const fixture = JSON.parse(readFileSync(fixturePath, 'utf8'));
const reader = await createRecognizer(readFileSync(join(dir, 'recognizer.wasm')), {
    weights: Uint8Array.from(fixture.weights.match(/../g), h => parseInt(h, 16)),
    alphabet: new TextEncoder().encode(fixture.alphabet),
});
assert.equal(typeof reader.analyzePage, 'function');
assert.equal(typeof reader.openPage, 'function');

// Fixture strokes hold channel arrays; the API takes point lists like recognize.
const points = ({ x, y, t, pressure }) => x.map((_, i) => ({ x: x[i], y: y[i], t: t[i], pressure: pressure[i] }));

function samePage(actual, expected) {
    assert.deepEqual(actual.layout, expected.layout);
    assert.equal(actual.results.length, expected.results.length);
    let delta = 0;
    for (const [i, r] of actual.results.entries()) delta = Math.max(delta, compare(r, expected.results[i]));
    return delta;
}

let delta = 0;
let edits = 0;
for (const page of fixture.pages) {
    const strokes = page.strokes.map(points);
    const editor = await reader.openPage({ languages: page.languages });
    for (let n = 1; n <= strokes.length; n++) {
        const options = { revision: n, ids: page.ids.slice(0, n), ruling: page.ruling ?? undefined };
        delta = Math.max(delta, samePage(await editor.preview(strokes.slice(0, n), options), page.previews[n - 1]));
        delta = Math.max(delta, samePage(await editor.update(strokes.slice(0, n), options), page.finals[n - 1]));
        edits++;
    }
    // A revision no newer than the last final one is stale.
    const last = { revision: strokes.length, ids: page.ids, ruling: page.ruling ?? undefined };
    await assert.rejects(editor.update(strokes, last), /stale page revision/);
    // Whole-page analysis gives the layout of the last final reading.
    const layout = await reader.analyzePage(strokes, { ruling: page.ruling ?? undefined });
    assert.deepEqual(layout, page.finals.at(-1).layout);
}
await assert.rejects(reader.analyzePage([[{ x: 0, y: 0 }]], { ids: [1, 2] }), /one nonnegative integer ID per stroke/);
await assert.rejects(
    reader.openPage().then(p => p.preview([], { revision: 0, ids: [] })),
    /revision must be a positive integer/,
);
console.log(`page API: ${edits} edits match native Rust, maximum score delta ${delta}`);
