// Optional parity check with the published bundle and a small inksynth corpus.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const [pkg, bundle, fixtures, corpus, out] = process.argv.slice(2);
if (!out) throw new Error('expected PACKAGE BUNDLE FIXTURES CORPUS NEW_OUTPUT_DIR');
const read = (...path) => readFileSync(join(...path));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
execFileSync('sha256sum', ['-c', 'SHA256SUMS'], { cwd: bundle, stdio: 'inherit' });
mkdirSync(out);

// inkrec batch needs a split index and v1 profile metadata. Copy traces verbatim.
const indexed = join(out, 'fixtures');
const manifest = {
    version: 1, hands: {}, counts: {}, texts_sha256: hash(read('data/texts.toml')),
    source: fixtures, seed: 7, files: {},
};
let id = 0;
for (const [language, samples] of [
    ['fr', [['connected', 'ete', 'word'], ['ecole', 'bonjour', 'word']]],
    ['en', [['everyday', 'hello-world', 'line']]],
]) {
    const group = 'test/' + language;
    mkdirSync(join(indexed, group), { recursive: true });
    manifest.counts[group] = samples.length;
    const rows = samples.map(([hand, slug, unit]) => {
        const name = hand + '-' + slug + '.inkml';
        const path = group + '/' + name;
        copyFileSync(join(fixtures, name), join(indexed, path));
        manifest.files[path] = hash(read(indexed, path));
        manifest.hands[hand] = 'test';
        return JSON.stringify({ id: ++id, path, hand, unit, reference_version: 1 });
    });
    writeFileSync(join(indexed, group, 'index.jsonl'), rows.join('\n') + '\n');
}
writeFileSync(join(indexed, 'manifest.json'), JSON.stringify(manifest, null, 2));

const { createRecognizer } = await import(pathToFileURL(join(pkg, 'recognizer.mjs')));
const wasm = new WebAssembly.Module(read(pkg, 'recognizer.wasm'));
const weights = read(bundle, 'model.safetensors');
const alphabet = read(bundle, 'model.alphabet.txt');
const readers = {};
for (const lang of ['fr', 'en']) {
    const lm = read(bundle, 'lm', lang + '-4.lm');
    readers[lang] = await createRecognizer(wasm, { weights, alphabet, lm });
}
const tuning = { beamWidth: 4, lmOrder: 4, lmWeight: 0.35, wordBonus: 1.5, charBonus: 1 };
for (const [input, name] of [[indexed, 'fixture-results'], [corpus, 'sample-results']]) {
    const results = join(out, name);
    execFileSync('target/release/inkrec', ['batch', join(bundle, 'model.safetensors'), input,
        'test', results, '--beam', '4', '--lm', join(bundle, 'lm'), '4', '0.35', '1.5', '1.0']);
    const hypotheses = [];
    for (const [lang, reader] of Object.entries(readers)) {
        const options = { languages: [lang], maxCandidates: 1 };
        const index = read(input, 'test', lang, 'index.jsonl').toString().trim().split('\n');
        for (const row of index) {
            const { id, path } = JSON.parse(row);
            const xml = read(input, path).toString();
            const result = await reader.recognizeInkML(xml, options);
            assert.deepEqual(await reader.recognizeInkML(xml, { ...options, ...tuning }), result, path);
            hypotheses.push(id + '\t' + (result.candidates[0]?.text ?? ''));
        }
    }
    assert.equal(hypotheses.join('\n') + '\n', read(results, 'hyps.tsv').toString());
    console.log(name, hypotheses.length, 'top readings match inkrec');
}
writeFileSync(join(out, 'parity.json'), JSON.stringify({
    node: process.version, build: read(pkg, 'build.txt').toString(), tuning, maxCandidates: 1,
    inputs: [indexed, corpus], bundle, script: hash(readFileSync(new URL(import.meta.url))),
}, null, 2));
