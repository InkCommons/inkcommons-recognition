// The Wasm `tta` option against the evaluation kit (ADR 0051): every line
// that `inkrec batch ... --tta N --beam 16` read must get the same best text
// from `recognizeInkML` with `{ tta: { variants: N } }`.
// usage: node tta-parity.mjs PACKAGE MODEL_DIR CORPUS_DIR BATCH_OUT:N...
//        node tta-parity.mjs --model SMOKE.json MODEL_DIR (writes the seeded smoke model)
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

if (process.argv[2] === '--model') {
    const [smoke, dir] = process.argv.slice(3);
    const { weights, alphabet } = JSON.parse(readFileSync(smoke, 'utf8'));
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, 'model.safetensors'), Uint8Array.from(weights));
    writeFileSync(join(dir, 'model.alphabet.txt'), alphabet);
    process.exit(0);
}
const [pkg, model, corpus, ...runs] = process.argv.slice(2);
if (!runs.length) throw new Error('expected PACKAGE MODEL_DIR CORPUS_DIR BATCH_OUT:N...');
const { createRecognizer } = await import(pathToFileURL(join(pkg, 'recognizer.mjs')));
const reader = await createRecognizer(readFileSync(join(pkg, 'recognizer.wasm')), {
    weights: readFileSync(join(model, 'model.safetensors')),
    alphabet: readFileSync(join(model, 'model.alphabet.txt')),
});
const table = file => new Map(readFileSync(file, 'utf8').split('\n').filter(Boolean)
    .map(line => line.split('\t')).map(([id, text = '']) => [id, text]));
let lines = 0, changed = 0;
for (const run of runs) {
    const [out, n] = run.split(':');
    const variants = Number(n);
    const meta = JSON.parse(readFileSync(join(out, 'run.json'), 'utf8'));
    assert.equal(meta.tta_pool, 4, `${out}: the default pool`);
    assert.equal(meta.tta.length, variants - 1, `${out}: ${variants} readings`);
    const hyps = table(join(out, 'hyps.tsv'));
    for (const language of ['fr', 'en']) {
        const index = readFileSync(join(corpus, meta.split ?? 'valid', language, 'index.jsonl'), 'utf8');
        for (const row of index.split('\n').filter(Boolean).map(JSON.parse)) {
            const xml = readFileSync(join(corpus, row.path), 'utf8');
            const options = { languages: [language], beamWidth: 16, markOrder: 'off' };
            const read = await reader.recognizeInkML(xml, { ...options, tta: { variants } });
            const plain = await reader.recognizeInkML(xml, options);
            const text = read.candidates[0]?.text ?? '';
            assert.equal(text, hyps.get(String(row.id)), `${out}: line ${row.id}`);
            lines++;
            if (text !== (plain.candidates[0]?.text ?? '')) changed++;
        }
    }
}
assert.ok(lines > 0);
console.log(`TTA parity with inkrec batch passed on ${lines} line readings (${changed} differ from the plain reading)`);
