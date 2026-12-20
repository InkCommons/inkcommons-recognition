// Write the capture ZIPs of crates/inbox/tests/data/site/ with the site's own
// writer (collection.mjs), as the evaluate page calls it: a words session
// adapted to the writer and a numbers session. Synthetic ink only.
// Usage: node crates/wasm/js/site-capture-zips.mjs <out-dir>
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { writeCaptureZip } from './collection.mjs';

const out = process.argv[2];
if (!out) throw new Error('usage: site-capture-zips.mjs <out-dir>');
mkdirSync(out, { recursive: true });

const model = { id: 'InkCommons/inkcommons-recognition-preview', revision: '9bb76c002674b0dd09ab7f14e42d3b50bf4daeca' };
const pool = { pool: 'inkcommons-text-prompts', version: 2,
    sha256: '561757a4a1d8dfee921abaaac823cefccc3fe30a7cf95bda82ef7a3db48f434e' };
const guides = { xHeight: 41.6, lineHeight: 160, baselineY: 112, unit: 'CSS px' };

// A wavy stroke ending with a lift point (pressure 0), as the pad records it.
function stroke(pointerType, i, j, pressures) {
    const points = pressures.map((pressure, k) => ({
        x: 20 + 30 * j + 7 * k + i, y: 60 + 9 * Math.sin(k + i), t: 100 * i + 40 * j + 16 * k, pressure,
    }));
    return { pointerType, points };
}

function reading(text, prompt, outputType, decoding) {
    const length = [...prompt].length;
    let errors = 0;
    for (let k = 0; k < Math.max(text.length, prompt.length); k++) errors += text[k] !== prompt[k];
    return { text, errors, cer: errors / length, model, outputType, decoding };
}

function save(name, blob) {
    return blob.arrayBuffer().then(bytes => writeFileSync(join(out, name), new Uint8Array(bytes)));
}

// Words: four of ten drawn prompts written, one skipped; adapted to the
// writer with one held out. Named credit, evaluation and training, CC BY 4.0.
{
    const words = [['w001', 'cat'], ['w002', 'sun'], ['w003', 'red'], ['w004', 'dog']];
    const decoding = { languages: ['en'], maxCandidates: 4, outputType: 'text', languageModel: 'lm/en-4.lm' };
    const read = ['cat', 'sur', 'red', 'dog'];
    const split = ['train', 'heldout', 'train', 'train'];
    const samples = words.map(([promptId, text], i) => ({
        prompt: text, text, promptId, category: 'words', outputType: 'text', guides,
        strokes: [stroke('pen', i, 0, [0.21, 0.48, 0.66, 0]), stroke('pen', i, 1, [0.3, 0.52, 0])],
        reading: reading(read[i], text, 'text', decoding),
        adaptedReading: { ...reading(text, text, 'text', decoding), adapter: 'ab'.repeat(32), split: split[i] },
    }));
    await save('words-adapted.zip', writeCaptureZip({
        list: 'en', device: 'computer', input: { method: 'pen-tablet', guessed: 'mouse' },
        draw: { ...pool, category: 'words', seed: 202, count: 10,
            ids: ['w001', 'w002', 'w003', 'w004', 'w005', 'w006', 'w007', 'w008', 'w009', 'w010'] },
        contributor: { version: 1, credit: 'named', name: 'Test Writer', uses: { evaluation: true, training: true } },
        licenceAccepted: true,
        run: { at: '2026-12-19T10:00:00.000Z', set: 'words', count: 4, skipped: 1, exact: 3, cer: 1 / 12,
            threshold: { exact: 0.7, cer: 0.1 }, low: false,
            categories: { words: { count: 4, exact: 3, cer: 1 / 12 } } },
        samples,
    }));
}

// Numbers: three prompts read as numbers, without a language model, by a
// finger on a phone. Anonymous, evaluation only, CC BY 4.0. No adaptation.
// Shown on a French page (`lang`): the decimal of n015 with a comma.
// With the writing times the pages record: first pen-down, last pen-up (UTC).
{
    const numbers = [['n004', '42'], ['n015', '3,14'], ['n009', '2026']];
    const decoding = { languages: ['fr'], maxCandidates: 4, outputType: 'number', languageModel: null };
    const read = ['42', '3,14', '2025'];
    const samples = numbers.map(([promptId, text], i) => ({
        prompt: text, text, promptId, category: 'numbers', outputType: 'number',
        lang: 'fr', startedAt: `2026-12-19T10:04:1${i}.250Z`, endedAt: `2026-12-19T10:04:1${i}.282Z`,
        strokes: [stroke('touch', i, 0, [1, 1, 0])],
        reading: reading(read[i], text, 'number', decoding),
    }));
    await save('numbers.zip', writeCaptureZip({
        list: 'fr', device: 'phone', input: { method: 'finger', guessed: 'finger' },
        draw: { ...pool, category: 'numbers', seed: 303, count: 3, ids: ['n004', 'n015', 'n009'] },
        contributor: { version: 1, credit: 'anonymous', uses: { evaluation: true, training: false } },
        licenceAccepted: true,
        run: { at: '2026-12-19T10:05:00.000Z', set: 'numbers', count: 3, skipped: 0, exact: 2, cer: 1 / 10,
            threshold: { exact: 0.7, cer: 0.1 }, low: false,
            categories: { numbers: { count: 3, exact: 2, cer: 1 / 10 } } },
        samples,
    }));
}

// Step 1 of the contributor path (docs/data/path-prompts.md), as Evaluate
// writes it with ?path=1 on a French page: the step's 36 prompts of path-v1
// in list order, seed 0, run set path-letters. Three written, by a mouse.
// Anonymous, evaluation only, CC BY 4.0.
{
    const path = { pool: 'inkcommons-path-prompts', version: 1,
        sha256: 'ac3ff55bd8c541e21070b0c3395ae437ada91f837348fb91eb41c6d6d2650b3f' };
    const letters = [['p001', 'a'], ['p002', 'b'], ['p003', 'd']];
    const decoding = { languages: ['fr'], maxCandidates: 4, outputType: 'text', languageModel: 'lm/fr-4.lm' };
    const read = ['a', 'h', 'd'];
    const samples = letters.map(([promptId, text], i) => ({
        prompt: text, text, promptId, category: 'letters', outputType: 'text', guides,
        lang: 'fr', startedAt: `2026-12-20T09:00:1${i}.250Z`, endedAt: `2026-12-20T09:00:1${i}.282Z`,
        strokes: [stroke('mouse', i, 0, [0.5, 0.5, 0])],
        reading: reading(read[i], text, 'text', decoding),
    }));
    const ids = Array.from({ length: 36 }, (_, i) => 'p' + String(i + 1).padStart(3, '0'));
    await save('path-letters.zip', writeCaptureZip({
        list: 'fr', device: 'computer', input: { method: 'mouse', guessed: 'mouse' },
        draw: { ...path, category: 'letters', seed: 0, count: 36, ids },
        contributor: { version: 1, credit: 'anonymous', uses: { evaluation: true, training: false } },
        licenceAccepted: true,
        run: { at: '2026-12-20T09:01:00.000Z', set: 'path-letters', count: 3, skipped: 0, exact: 2, cer: 1 / 3,
            threshold: { exact: 0.7, cer: 0.1 }, low: false,
            categories: { letters: { count: 3, exact: 2, cer: 1 / 3 } } },
        samples,
    }));
}
