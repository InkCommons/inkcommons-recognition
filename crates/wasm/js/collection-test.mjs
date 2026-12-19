import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { rulingIds } from './collection.mjs';

const stroke = (pointerType, x) => ({ pointerType, points: [
    { x, y: 1, t: 101, pressure: 0.25 }, { x: 2, y: 4, t: 103.5, pressure: 0 },
] });
export const capture = { list: 'fr', device: 'phone', samples: [
    { prompt: 'été', text: 'été', strokes: [stroke('pen', -1.5),
        { pointerType: 'touch', points: [{ x: 3, y: -4, t: 106, pressure: 0.5 }] }] },
    { prompt: 'très', text: "cœur & <l'été> 🖋", strokes: [stroke('mouse', 1)] },
] };

// A synthetic v1 capture written before ADR 0025, without a contributor object.
const captureV1 = Buffer.from(
    'UEsDBAoAAAAAAAAAIQAvMVFYnwIAAJ8CAAAPAAAAd29yZC0wMDAxLmlua21sPD94bWwgdmVyc2lvbj0iMS4wIiBlbmNvZGlu' +
    'Zz0iVVRGLTgiPz4KPGluayB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMy9JbmtNTCI+CiAgPGNvbnRleHQ+CiAgICA8' +
    'dHJhY2VGb3JtYXQ+CiAgICAgIDxjaGFubmVsIG5hbWU9IlgiIHR5cGU9ImRlY2ltYWwiLz4KICAgICAgPGNoYW5uZWwgbmFt' +
    'ZT0iWSIgdHlwZT0iZGVjaW1hbCIvPgogICAgICA8Y2hhbm5lbCBuYW1lPSJUIiB0eXBlPSJkZWNpbWFsIiB1bml0cz0ibXMi' +
    'Lz4KICAgICAgPGNoYW5uZWwgbmFtZT0iRiIgdHlwZT0iZGVjaW1hbCIvPgogICAgPC90cmFjZUZvcm1hdD4KICA8L2NvbnRl' +
    'eHQ+CiAgPGFubm90YXRpb24gdHlwZT0idHJ1dGgiPmhpPC9hbm5vdGF0aW9uPgogIDxhbm5vdGF0aW9uIHR5cGU9InNvdXJj' +
    'ZSI+aW5rY29tbW9ucy1jYXB0dXJlPC9hbm5vdGF0aW9uPgogIDxhbm5vdGF0aW9uIHR5cGU9Imxhbmd1YWdlIj5lbjwvYW5u' +
    'b3RhdGlvbj4KICA8YW5ub3RhdGlvbiB0eXBlPSJpbmtjb21tb25zLXByb2ZpbGUiIGVuY29kaW5nPSJhcHBsaWNhdGlvbi9q' +
    'c29uIj57InZlcnNpb24iOjEsInRyYWNlSWRzIjpbInQwIl0sInRydXRoU3BhbnMiOltdLCJyZWNvZ25pdGlvbiI6bnVsbH08' +
    'L2Fubm90YXRpb24+CiAgPHRyYWNlIHhtbDppZD0idDAiPjEgMiAwIDAuNSwgMyAxIDQgMDwvdHJhY2U+CjwvaW5rPgpQSwME' +
    'CgAAAAAAAAAhAL1pekUNAAAADQAAAAgAAAByZWZzLnRzdndvcmQtMDAwMQloaQpQSwMECgAAAAAAAAAhADCvMQ2NAQAAjQEA' +
    'AA0AAABtYW5pZmVzdC5qc29uewogICJ2ZXJzaW9uIjogMSwKICAibGlzdCI6ICJlbiIsCiAgImxhbmd1YWdlIjogImVuIiwK' +
    'ICAiZGV2aWNlIjogInVuc3BlY2lmaWVkIiwKICAidW5pdHMiOiB7CiAgICAiWCI6ICJDU1MgcHgiLAogICAgIlkiOiAiQ1NT' +
    'IHB4IiwKICAgICJUIjogIm1zIGZyb20gZmlyc3QgcG9pbnQgb2Ygc2FtcGxlIiwKICAgICJGIjogIlBvaW50ZXJFdmVudC5w' +
    'cmVzc3VyZSIKICB9LAogICJzYW1wbGVzIjogWwogICAgewogICAgICAiaWQiOiAid29yZC0wMDAxIiwKICAgICAgImZpbGUi' +
    'OiAid29yZC0wMDAxLmlua21sIiwKICAgICAgInByb21wdCI6ICJoaSIsCiAgICAgICJjb3JyZWN0ZWQiOiBmYWxzZSwKICAg' +
    'ICAgInBvaW50ZXJUeXBlcyI6IFsKICAgICAgICAicGVuIgogICAgICBdCiAgICB9CiAgXQp9ClBLAQIKAAoAAAAAAAAAIQAv' +
    'MVFYnwIAAJ8CAAAPAAAAAAAAAAAAAAAAAAAAAAB3b3JkLTAwMDEuaW5rbWxQSwECCgAKAAAAAAAAACEAvWl6RQ0AAAANAAAA' +
    'CAAAAAAAAAAAAAAAAADMAgAAcmVmcy50c3ZQSwECCgAKAAAAAAAAACEAMK8xDY0BAACNAQAADQAAAAAAAAAAAAAAAAD/AgAA' +
    'bWFuaWZlc3QuanNvblBLBQYAAAAAAwADAK4AAAC3BAAAAAA=', 'base64');

const personal = { version: 1, credit: 'anonymous', uses: { evaluation: false, training: false } };

export async function testCollection({ readCaptureZip, writeCaptureZip, inkmlDocument, licence, inputMethods }, reader) {
    const file = writeCaptureZip(capture);
    assert.equal(file.type, 'application/zip');
    const bytes = new Uint8Array(await file.arrayBuffer());
    // Manifest v2 (ADR 0025) with publishable: false. The v1 bytes matched the site's capture/export.js at d89eb2c.
    assert.equal(createHash('sha256').update(bytes).digest('hex'), 'e4d86943e76efed5b47681981cc23687c00b3f12aedd093d5cd3ad982ed82b3b');
    const collection = await readCaptureZip(file);
    assert.deepEqual(collection.contributor, personal);
    assert.equal(collection.licenceAccepted, false);
    // Without the optional input and run: method unknown.
    assert.deepEqual(collection.input, { method: 'unknown' });
    assert.equal(collection.run, null);
    assert.ok(collection.samples.every(s => !('reading' in s)));
    // Captures before the prompt pools carry no draw.
    assert.equal(collection.draw, null);
    assert.ok(collection.samples.every(s => !('promptId' in s) && !('category' in s)));
    assert.equal(collection.publishable, false);
    assert.equal(inkmlDocument(capture.samples[0].strokes, 'été', 'fr'), collection.samples[0].ink);
    const [first, second] = collection.samples;
    assert.equal(collection.language, 'fr');
    assert.equal(collection.device, 'phone');
    assert.deepEqual(first.pointerTypes, ['pen', 'touch']);
    assert.ok(first.ink.includes('<trace xml:id="t0">-1.5 1 0 0.25, 2 4 2.5 0</trace>'));
    await testPressure({ readCaptureZip, writeCaptureZip }, collection, file);
    assert.ok(first.ink.includes('<trace xml:id="t1">3 -4 5 0.5</trace>'));
    assert.equal(second.prompt, 'très');
    assert.equal(second.text, capture.samples[1].text);
    assert.ok(second.ink.includes("cœur &amp; &lt;l'été&gt; 🖋"));
    assert.deepEqual(new Uint8Array(await writeCaptureZip(collection).arrayBuffer()), bytes);
    // Capture labels need review against the active model's alphabet.
    await assert.rejects(reader.rebuildAdapter(collection.samples), /unknown character/);
    const reviewed = await readCaptureZip(writeCaptureZip({ ...collection,
        samples: collection.samples.map(s => ({ ...s, text: 'é' })) }));
    assert.equal((await reader.rebuildAdapter(reviewed.samples)).training, 1);

    const edited = { ...second, text: '$& <é>', baseReading: 'local', created: 12 };
    const again = await readCaptureZip(writeCaptureZip({ ...collection, samples: [edited] }));
    assert.deepEqual(again.samples, [{ ...second, text: edited.text,
        ink: second.ink.replace("cœur &amp; &lt;l'été&gt; 🖋", '$$&amp; &lt;é&gt;') }]);
    for (const bad of [{ text: 'bad\tlabel' }, { excluded: true }, { pointerTypes: [] },
        { strokes: [] }, { ink: first.ink.replace('t0', 't9') }, { ink: first.ink.replace('0.25', 'NaN') }]) {
        assert.throws(() => writeCaptureZip({ ...collection, samples: [{ ...first, ...bad }] }));
    }
    await assert.rejects(readCaptureZip(bytes.subarray(1)));
    await testContributor({ readCaptureZip, writeCaptureZip }, collection);
    await testLicence({ readCaptureZip, writeCaptureZip, licence }, collection);
    await testInput({ readCaptureZip, writeCaptureZip, inputMethods }, collection);
    await testReadings({ readCaptureZip, writeCaptureZip }, collection);
    await testDraw({ readCaptureZip, writeCaptureZip }, collection);
    await testGuides({ readCaptureZip, writeCaptureZip }, collection);
    await testLang({ readCaptureZip, writeCaptureZip }, collection);
    await testTimes({ readCaptureZip, writeCaptureZip }, collection);
    await testAdapted({ readCaptureZip, writeCaptureZip }, collection);
    for (const index of [8, 14, 30, 75, bytes.length - 30, bytes.length - 7]) {
        const bad = bytes.slice();
        bad[index] ^= 1;
        await assert.rejects(readCaptureZip(bad));
    }
}

async function testContributor({ readCaptureZip, writeCaptureZip }, collection) {
    const contributorOf = async c => (await readCaptureZip(writeCaptureZip({ ...collection, contributor: c }))).contributor;
    const manifestOf = async c => JSON.parse((await unpack(writeCaptureZip({ ...collection, contributor: c })))
        .get('manifest.json'));

    // Old ZIPs were never collected under consent: they read as personal exports.
    const old = await readCaptureZip(new Uint8Array(captureV1));
    assert.equal(old.samples[0].text, 'hi');
    assert.deepEqual(old.contributor, personal);
    assert.equal((await manifestOf(old.contributor)).version, 2);

    const manifest = await manifestOf(undefined);
    assert.deepEqual(Object.keys(manifest), ['version', 'list', 'language', 'device', 'units', 'contributor', 'publishable',
        'samples']);
    assert.equal(manifest.publishable, false);
    assert.equal(old.licenceAccepted, false);
    assert.equal(old.publishable, false);
    assert.deepEqual(manifest.contributor, personal);

    for (const uses of [{ evaluation: false, training: false }, { evaluation: true, training: false },
        { evaluation: true, training: true }]) {
        assert.deepEqual(await contributorOf({ credit: 'anonymous', uses }), { ...personal, uses });
    }
    // Names are a free choice: pseudonyms, symbols and any script, normalised to NFC.
    for (const [name, stored] of [['Zoe\u0301 M.', 'Zoé M.'], ['ink_fox 42', 'ink_fox 42'], ['名前 ✍', '名前 ✍'],
        ['x'.repeat(64), 'x'.repeat(64)]]) {
        const named = { credit: 'named', name, uses: { evaluation: true, training: false } };
        assert.deepEqual(await contributorOf(named), { version: 1, ...named, name: stored });
    }
    const bad = [
        { credit: 'anonymous', name: 'Ann', uses: { evaluation: true, training: false } },
        { credit: 'named', uses: { evaluation: true, training: false } },
        { credit: 'public', uses: { evaluation: true, training: false } },
        { credit: 'anonymous', uses: { evaluation: false, training: true } },
        { credit: 'anonymous', uses: { evaluation: 'yes', training: false } },
        { credit: 'anonymous', uses: { evaluation: true } },
        { credit: 'anonymous', uses: { evaluation: true, training: 'yes' } },
        { credit: 'anonymous', uses: { evaluation: true, training: false, profiling: false } },
        { credit: 'anonymous', email: 'a@example.org', uses: { evaluation: true, training: false } },
        { version: 2, credit: 'anonymous', uses: { evaluation: true, training: false } },
        null,
    ];
    for (const name of ['', ' Ann', 'Ann ', 'A  B', 'A\nB', 'A\tB', 'A\u200bB', 'A\u202eB', 'A\u0000', '\u0301A',
        '\ue000', 'x'.repeat(65), 42]) {
        bad.push({ credit: 'named', name, uses: { evaluation: true, training: false } });
    }
    for (const contributor of bad) {
        assert.throws(() => writeCaptureZip({ ...collection, contributor }), /contributor/, JSON.stringify(contributor));
    }

    // The reader is as strict as the writer, and versions must match the contributor.
    const rewrite = async edit => {
        const files = await unpack(writeCaptureZip(collection));
        const manifest = JSON.parse(files.get('manifest.json'));
        edit(manifest);
        files.set('manifest.json', JSON.stringify(manifest, null, 2) + '\n');
        return storeZip([...files]);
    };
    for (const edit of [m => { delete m.contributor; }, m => { m.version = 1; }, m => { m.version = 3; },
        m => { m.contributor.name = 'Ann'; }, m => { m.contributor.uses.training = 1; },
        m => { m.contributor.uses.training = true; },
        m => { m.contributor.credit = 'named'; m.contributor.name = 'e\u0301'; }, m => { m.extra = true; }]) {
        await assert.rejects(readCaptureZip(await rewrite(edit)), /invalid capture/);
    }
    const named = await rewrite(m => { m.contributor = { version: 1, credit: 'named', name: 'Zoé', uses: m.contributor.uses }; });
    assert.equal((await readCaptureZip(named)).contributor.name, 'Zoé');
}

// CC BY 4.0 for word captures, written as in the maths capture. Optional:
// v2 ZIPs written before it, and every personal export, are not publishable.
async function testLicence({ readCaptureZip, writeCaptureZip, licence }, collection) {
    const cc = { id: 'CC-BY-4.0', url: 'https://creativecommons.org/licenses/by/4.0/legalcode.en' };
    assert.deepEqual(licence, cc);
    const evaluation = { credit: 'anonymous', uses: { evaluation: true, training: true } };
    const manifestOf = async options => JSON.parse((await unpack(writeCaptureZip({ ...collection, ...options })))
        .get('manifest.json'));

    const contribution = await manifestOf({ contributor: evaluation, licenceAccepted: true });
    assert.deepEqual(Object.keys(contribution), ['version', 'list', 'language', 'device', 'units', 'contributor',
        'licence', 'publishable', 'samples']);
    assert.equal(contribution.version, 2);
    assert.deepEqual(contribution.licence, { ...cc, accepted: true });
    assert.equal(contribution.publishable, true);
    const read = await readCaptureZip(writeCaptureZip({ ...collection, contributor: evaluation, licenceAccepted: true }));
    assert.equal(read.licenceAccepted, true);
    assert.equal(read.publishable, true);
    // Rewriting a read collection keeps its licence.
    assert.equal((await manifestOf({ ...read })).publishable, true);

    // Licence without evaluation: recorded, not publishable. Uses without licence: no licence, not publishable.
    const licensed = await manifestOf({ licenceAccepted: true });
    assert.deepEqual(licensed.licence, { ...cc, accepted: true });
    assert.equal(licensed.publishable, false);
    const unlicensed = await manifestOf({ contributor: evaluation });
    assert.equal('licence' in unlicensed, false);
    assert.equal(unlicensed.publishable, false);
    for (const licenceAccepted of ['yes', 1, null]) {
        assert.throws(() => writeCaptureZip({ ...collection, licenceAccepted }), /licence/);
    }

    const rewrite = async (options, edit) => {
        const files = await unpack(writeCaptureZip({ ...collection, ...options }));
        const manifest = JSON.parse(files.get('manifest.json'));
        edit(manifest);
        files.set('manifest.json', JSON.stringify(manifest, null, 2) + '\n');
        return storeZip([...files]);
    };
    // A v2 ZIP written before the field still reads, as not publishable.
    const before = await readCaptureZip(await rewrite({ contributor: evaluation }, m => { delete m.publishable; }));
    assert.deepEqual([before.licenceAccepted, before.publishable, before.contributor.uses.evaluation], [false, false, true]);
    // A licence the writer did not accept is the same as none.
    const declined = await readCaptureZip(await rewrite({ contributor: evaluation, licenceAccepted: true },
        m => { m.licence.accepted = false; m.publishable = false; }));
    assert.deepEqual([declined.licenceAccepted, declined.publishable], [false, false]);
    const contribute = { contributor: evaluation, licenceAccepted: true };
    for (const [options, edit] of [
        [contribute, m => { m.publishable = false; }],
        [contribute, m => { delete m.publishable; }],
        [contribute, m => { m.licence.id = 'CC-BY-NC-4.0'; }],
        [contribute, m => { m.licence.url = 'https://example.org/'; }],
        [contribute, m => { m.licence.accepted = 'yes'; }],
        [contribute, m => { m.licence.scope = 'all'; }],
        [contribute, m => { m.licence = 'CC-BY-4.0'; }],
        [{ contributor: evaluation }, m => { m.publishable = true; }],
        [{ contributor: evaluation }, m => { m.publishable = 'no'; }],
        [{}, m => { m.version = 1; delete m.contributor; }],
    ]) {
        await assert.rejects(readCaptureZip(await rewrite(options, edit)), /invalid capture/, edit.toString());
    }
}

// The writer's input method (M1.5): optional, enum checked. No device model.
async function testInput({ readCaptureZip, writeCaptureZip, inputMethods }, collection) {
    assert.deepEqual(inputMethods, ['finger', 'stylus-screen', 'pen-tablet', 'mouse', 'trackpad', 'other']);
    const manifestOf = async options => JSON.parse((await unpack(writeCaptureZip({ ...collection, ...options })))
        .get('manifest.json'));
    const input = { method: 'pen-tablet', guessed: 'stylus-screen' };
    const written = await manifestOf({ input });
    assert.deepEqual(Object.keys(written), ['version', 'list', 'language', 'device', 'input', 'units',
        'contributor', 'publishable', 'samples']);
    assert.equal(written.version, 2);
    assert.deepEqual(written.input, input);
    const read = await readCaptureZip(writeCaptureZip({ ...collection, input }));
    assert.deepEqual(read.input, input);
    assert.equal('deviceModel' in read, false);
    // A read collection writes its input again; an old one ("unknown") writes none.
    assert.deepEqual((await manifestOf({ ...read })).input, input);
    assert.equal('input' in (await manifestOf({ input: { method: 'unknown' } })), false);
    for (const method of inputMethods.filter(m => m !== 'other')) {
        assert.deepEqual((await manifestOf({ input: { method, guessed: 'mouse' } })).input, { method, guessed: 'mouse' });
    }
    const other = await manifestOf({ input: { method: 'other', detail: ' Voice  control ', guessed: 'finger' } });
    assert.deepEqual(other.input, { method: 'other', detail: 'Voice control', guessed: 'finger' });
    for (const bad of [{ method: 'pen', guessed: 'mouse' }, { method: 'mouse' }, { method: 'mouse', guessed: 'pen' },
        { method: 'other', guessed: 'mouse' }, { method: 'other', detail: '', guessed: 'mouse' },
        { method: 'mouse', detail: 'x', guessed: 'mouse' }, { method: 'mouse', guessed: 'mouse', extra: 1 },
        { method: 'other', detail: 'x'.repeat(65), guessed: 'mouse' }, 'mouse']) {
        assert.throws(() => writeCaptureZip({ ...collection, input: bad }), /input/, JSON.stringify(bad));
    }
    // No device model field: it would invite brand names.
    assert.equal('deviceModel' in (await manifestOf({ deviceModel: 'x' })), false);
    const rewrite = async edit => {
        const files = await unpack(writeCaptureZip({ ...collection, input }));
        const manifest = JSON.parse(files.get('manifest.json'));
        edit(manifest);
        files.set('manifest.json', JSON.stringify(manifest, null, 2) + '\n');
        return storeZip([...files]);
    };
    for (const edit of [m => { m.input.method = 'unknown'; }, m => { m.input.guessed = 'pen'; }, m => { delete m.input.guessed; },
        m => { m.input.detail = 'x'; }, m => { m.deviceModel = 'x'; }, m => { m.version = 1; delete m.contributor; delete m.publishable; }]) {
        await assert.rejects(readCaptureZip(await rewrite(edit)), /invalid capture/, edit.toString());
    }
}

// The evaluate page's readings per sample and the summary of its run.
async function testReadings({ readCaptureZip, writeCaptureZip }, collection) {
    const model = { id: 'InkCommons/inkcommons-recognition-preview', revision: '9bb76c002674b0dd09ab7f14e42d3b50bf4daeca' };
    const decoding = { languages: ['fr'], maxCandidates: 4, beamWidth: 4, lmOrder: 4, lmWeight: 0.35, wordBonus: 1.5,
        charBonus: 1, outputType: 'text', languageModel: 'lm/fr-4.lm' };
    const reading = (text, errors, cer) => ({ text, errors, cer, model, outputType: 'text', decoding });
    const samples = collection.samples.map((s, i) => ({ ...s, reading: i ? reading('cœur', 2, 0.125) : reading('été', 0, 0) }));
    const run = { at: '2026-12-19T10:20:30.400Z', set: 'words', count: 2, skipped: 1, exact: 1, cer: 0.1,
        threshold: { exact: 0.7, cer: 0.1 }, low: true };
    const zip = writeCaptureZip({ ...collection, samples, run });
    const manifest = JSON.parse((await unpack(zip)).get('manifest.json'));
    assert.deepEqual(Object.keys(manifest), ['version', 'list', 'language', 'device', 'units', 'contributor',
        'publishable', 'run', 'samples']);
    assert.deepEqual(manifest.run, run);
    assert.deepEqual(Object.keys(manifest.samples[0]), ['id', 'file', 'prompt', 'corrected', 'pointerTypes', 'pressure', 'reading']);
    assert.deepEqual(manifest.samples[1].reading, reading('cœur', 2, 0.125));
    const read = await readCaptureZip(zip);
    assert.deepEqual(read.run, run);
    assert.deepEqual(read.samples.map(s => s.reading.text), ['été', 'cœur']);
    // Rewriting keeps the readings. A run needs a reading for every sample.
    assert.deepEqual(JSON.parse((await unpack(writeCaptureZip({ ...read }))).get('manifest.json')).run, run);
    assert.throws(() => writeCaptureZip({ ...collection, run }), /run/);
    assert.throws(() => writeCaptureZip({ ...collection, samples: samples.slice(1), run }), /run/);
    for (const bad of [{ text: 'a\tb' }, { errors: -1 }, { errors: 1.5 }, { cer: NaN }, { model: { id: 'x', revision: 'main' } },
        { model: { id: 'a/b', revision: 'abc' } }, { outputType: 'formula' }, { decoding: { 'bad key': 1 } },
        { decoding: { nested: { a: 1 } } }, { extra: true }]) {
        const one = [{ ...samples[0], reading: { ...samples[0].reading, ...bad } }];
        assert.throws(() => writeCaptureZip({ ...collection, samples: one }), /reading|decoding/, JSON.stringify(bad));
    }
    for (const bad of [{ at: '2026-12-19 10:20' }, { count: 3 }, { exact: 3 }, { set: 'Words!' }, { low: 'yes' },
        { threshold: { exact: 2, cer: 0.1 } }, { extra: 1 }]) {
        assert.throws(() => writeCaptureZip({ ...collection, samples, run: { ...run, ...bad } }), /run/, JSON.stringify(bad));
    }
    // Readers reject unknown sample fields; local readings stay out of the ZIP.
    const files = await unpack(zip);
    const edited = JSON.parse(files.get('manifest.json'));
    edited.samples[0].baseReading = 'x';
    files.set('manifest.json', JSON.stringify(edited, null, 2) + '\n');
    await assert.rejects(readCaptureZip(storeZip([...files])), /invalid capture sample fields/);
}

// Per-sample pressure range, derived from the F channel: equal values flag a
// pen reaching the browser as a mouse. Old ZIPs without it still read.
async function testPressure({ readCaptureZip, writeCaptureZip }, collection, file) {
    const files = await unpack(file);
    const manifest = JSON.parse(files.get('manifest.json'));
    const ranges = manifest.samples.map(s => s.pressure);
    assert.deepEqual(collection.samples.map(s => s.pressure), ranges);
    for (const [i, sample] of collection.samples.entries()) {
        const f = [...sample.ink.matchAll(/<trace xml:id="t\d+">([^<]*)<\/trace>/g)]
            .flatMap(m => m[1].split(', ').map(p => Number(p.split(' ')[3])));
        // Lift points (pressure 0) are left out of the range.
        const writing = f.filter(v => v !== 0);
        assert.deepEqual(ranges[i], { min: Math.min(...writing), max: Math.max(...writing) });
    }
    assert.deepEqual(ranges, [{ min: 0.25, max: 0.5 }, { min: 0.25, max: 0.25 }]);
    // A mouse: 0.5 while pressed and 0 at the release, so min equals max.
    const lifted = writeCaptureZip({ list: 'en', samples: [{ text: 'hi', strokes: [{ pointerType: 'mouse',
        points: [{ x: 0, y: 0, t: 0, pressure: 0.5 }, { x: 3, y: 4, t: 8, pressure: 0 }] }] }] });
    assert.deepEqual((await readCaptureZip(lifted)).samples[0].pressure, { min: 0.5, max: 0.5 });
    // Only lift points: 0 to 0.
    const none = writeCaptureZip({ list: 'en', samples: [{ text: 'hi', strokes: [{ pointerType: 'pen',
        points: [{ x: 0, y: 0, t: 0, pressure: 0 }, { x: 3, y: 4, t: 8, pressure: 0 }] }] }] });
    assert.deepEqual((await readCaptureZip(none)).samples[0].pressure, { min: 0, max: 0 });
    // Constant pressure, as from a mouse or a pen in mouse mode: min equals max.
    const flat = writeCaptureZip({ list: 'en', samples: [{ text: 'hi', strokes: [{ pointerType: 'mouse',
        points: [{ x: 0, y: 0, t: 0, pressure: 0.5 }, { x: 3, y: 4, t: 8, pressure: 0.5 }] }] }] });
    assert.deepEqual((await readCaptureZip(flat)).samples[0].pressure, { min: 0.5, max: 0.5 });
    // A manifest that contradicts the ink is rejected; one without the field reads.
    for (const [edit, valid] of [[s => { s.pressure = { min: 0, max: 0.9 }; }, false],
        [s => { s.pressure = { min: 0, max: 0.25 }; }, false],
        // Written before lift points were left out: accepted, read with the new rule.
        [s => { s.pressure = { min: 0, max: 0.5 }; }, true],
        [s => { s.pressure = { min: 0, max: 0.25, mean: 0.1 }; }, false], [s => { delete s.pressure; }, true]]) {
        const copy = structuredClone(manifest);
        edit(copy.samples[0]);
        files.set('manifest.json', JSON.stringify(copy, null, 2) + '\n');
        const read = readCaptureZip(storeZip([...files]));
        if (valid) assert.deepEqual((await read).samples[0].pressure, ranges[0]);
        else await assert.rejects(read, /pressure|sample fields/);
    }
}

// The reading after adapting the model to the writer: same model and reading
// type as `reading`, the adapter's SHA-256 and the sample's split. Optional.
async function testAdapted({ readCaptureZip, writeCaptureZip }, collection) {
    const model = { id: 'InkCommons/inkcommons-recognition-preview', revision: '9bb76c002674b0dd09ab7f14e42d3b50bf4daeca' };
    const reading = text => ({ text, errors: 1, cer: 0.25, model, outputType: 'text', decoding: { beamWidth: 4 } });
    const adapter = 'ab'.repeat(32);
    const adaptedReading = (text, split) => ({ ...reading(text), errors: 0, cer: 0, adapter, split });
    const samples = [
        { ...collection.samples[0], reading: reading('ete'), adaptedReading: adaptedReading('été', 'train') },
        { ...collection.samples[1], reading: reading('cour'), adaptedReading: adaptedReading('cœur', 'heldout') },
    ];
    const zip = writeCaptureZip({ ...collection, samples });
    const manifest = JSON.parse((await unpack(zip)).get('manifest.json'));
    assert.deepEqual(Object.keys(manifest.samples[0]).slice(-2), ['reading', 'adaptedReading']);
    assert.deepEqual(manifest.samples[1].adaptedReading, adaptedReading('cœur', 'heldout'));
    const read = await readCaptureZip(zip);
    assert.deepEqual(read.samples.map(s => s.adaptedReading.split), ['train', 'heldout']);
    // Rewriting keeps them byte for byte; samples without one stay without.
    assert.deepEqual(new Uint8Array(await writeCaptureZip(read).arrayBuffer()), new Uint8Array(await zip.arrayBuffer()));
    const one = await readCaptureZip(writeCaptureZip({ ...collection, samples: [samples[0], { ...samples[1], adaptedReading: undefined }] }));
    assert.ok(!('adaptedReading' in one.samples[1]));
    for (const [bad, fields] of [
        [{ split: 'test' }, null], [{ adapter: 'AB'.repeat(32) }, null], [{ adapter: 'ab' }, null],
        [{ outputType: 'number' }, null], [{ model: { ...model, revision: 'local' } }, null], [{ text: 'a\tb' }, null],
        [{ extra: 1 }, null], [{ adapter: 'cd'.repeat(32) }, 1], [null, 'no reading']]) {
        const edited = samples.map((s, i) => ({ ...s }));
        if (fields === 'no reading') delete edited[0].reading;
        else edited[fields ?? 0] = { ...edited[fields ?? 0], adaptedReading: { ...edited[fields ?? 0].adaptedReading, ...bad } };
        assert.throws(() => writeCaptureZip({ ...collection, samples: edited }), /adapted reading/, JSON.stringify(bad));
        const files = await unpack(zip);
        const json = JSON.parse(files.get('manifest.json'));
        if (fields === 'no reading') delete json.samples[0].reading;
        else Object.assign(json.samples[fields ?? 0].adaptedReading, bad);
        files.set('manifest.json', JSON.stringify(json, null, 2) + '\n');
        await assert.rejects(readCaptureZip(storeZip([...files])), /adapted reading/, JSON.stringify(bad));
    }
}

// The pad's guide geometry per sample, in ink coordinates. Optional: kept on
// read and rewrite, absent from older ZIPs, checked when present.
// The page language of a sample: optional, fr or en, kept on read and rewrite.
// The text keeps the decimal separator it was written with, whatever `lang`.
async function testLang({ readCaptureZip, writeCaptureZip }, collection) {
    assert.ok(collection.samples.every(s => !('lang' in s)));
    const pad = (text, lang) => ({ text, lang, strokes: [{ pointerType: 'pen',
        points: [{ x: 0, y: 0, t: 0, pressure: 0.5 }] }] });
    const zip = writeCaptureZip({ list: 'fr', samples: [pad('3,14', 'fr'), pad('3.14', 'en'),
        pad('-273,15', 'en'), { ...pad('42'), lang: undefined }] });
    const manifest = JSON.parse((await unpack(zip)).get('manifest.json'));
    assert.deepEqual(manifest.samples.map(s => s.lang), ['fr', 'en', 'en', undefined]);
    assert.deepEqual(Object.keys(manifest.samples[0]), ['id', 'file', 'prompt', 'corrected', 'pointerTypes', 'pressure', 'lang']);
    const read = await readCaptureZip(zip);
    assert.deepEqual(read.samples.map(s => [s.text, s.lang]),
        [['3,14', 'fr'], ['3.14', 'en'], ['-273,15', 'en'], ['42', undefined]]);
    assert.ok(!('lang' in read.samples[3]));
    assert.deepEqual(new Uint8Array(await writeCaptureZip(read).arrayBuffer()), new Uint8Array(await zip.arrayBuffer()));
    for (const bad of ['FR', 'und', 'de', '', 1]) {
        assert.throws(() => writeCaptureZip({ list: 'fr', samples: [pad('3,14', bad)] }), /lang/, String(bad));
        const files = await unpack(zip);
        const edited = JSON.parse(files.get('manifest.json'));
        edited.samples[0].lang = bad;
        files.set('manifest.json', JSON.stringify(edited, null, 2) + '\n');
        await assert.rejects(readCaptureZip(storeZip([...files])), /lang/, String(bad));
    }
}

// When a sample was written: optional startedAt and endedAt, ISO 8601 UTC
// with milliseconds, both or neither, in order. The InkML context timestamp
// equals startedAt and is there only with it. Kept as written.
async function testTimes({ readCaptureZip, writeCaptureZip }, collection) {
    assert.ok(collection.samples.every(s => !('startedAt' in s) && !(/<timestamp/.test(s.ink))));
    const [a, b] = ['2026-12-19T17:17:15.851Z', '2026-12-19T17:17:16.402Z'];
    const pad = (text, times) => ({ text, lang: 'fr', ...times, strokes: [{ pointerType: 'pen',
        points: [{ x: 0, y: 0, t: 5, pressure: 0.5 }, { x: 1, y: 1, t: 556, pressure: 0 }] }] });
    const zip = writeCaptureZip({ list: 'fr', samples: [pad('un', { startedAt: a, endedAt: b }), pad('deux')] });
    const files = await unpack(zip);
    const manifest = JSON.parse(files.get('manifest.json'));
    assert.deepEqual(Object.keys(manifest.samples[0]),
        ['id', 'file', 'prompt', 'corrected', 'pointerTypes', 'pressure', 'lang', 'startedAt', 'endedAt']);
    assert.deepEqual([manifest.samples[0].startedAt, manifest.samples[0].endedAt], [a, b]);
    assert.ok(!('startedAt' in manifest.samples[1]) && !('endedAt' in manifest.samples[1]));
    assert.ok(files.get('word-0001.inkml').includes(
        `    </traceFormat>\n    <timestamp xml:id="start" timeString="${a}"/>\n  </context>\n`));
    assert.ok(!files.get('word-0002.inkml').includes('<timestamp'));
    const read = await readCaptureZip(zip);
    assert.deepEqual(read.samples.map(s => [s.startedAt, s.endedAt]), [[a, b], [undefined, undefined]]);
    assert.ok(!('startedAt' in read.samples[1]));
    assert.deepEqual(new Uint8Array(await writeCaptureZip(read).arrayBuffer()), new Uint8Array(await zip.arrayBuffer()));
    const bad = [
        { startedAt: '2026-12-19T17:17:15Z', endedAt: b },
        { startedAt: a, endedAt: '2026-12-19 17:17:16.402Z' },
        { startedAt: '2026-02-30T17:17:15.851Z', endedAt: b },
        { startedAt: a },
        { endedAt: b },
        { startedAt: b, endedAt: a },
    ];
    for (const times of bad) {
        assert.throws(() => writeCaptureZip({ list: 'fr', samples: [pad('un', times)] }), /sample time/, JSON.stringify(times));
        const edited = JSON.parse(files.get('manifest.json'));
        delete edited.samples[0].startedAt;
        delete edited.samples[0].endedAt;
        Object.assign(edited.samples[0], times);
        const copy = new Map(files).set('manifest.json', JSON.stringify(edited, null, 2) + '\n');
        await assert.rejects(readCaptureZip(storeZip([...copy])), /sample time/, JSON.stringify(times));
    }
    // Null keys are not "absent" in a manifest.
    const nulls = JSON.parse(files.get('manifest.json'));
    Object.assign(nulls.samples[1], { startedAt: null, endedAt: null });
    await assert.rejects(readCaptureZip(storeZip([...new Map(files).set('manifest.json', JSON.stringify(nulls))])), /sample time/);
    // The InkML timestamp must equal startedAt, and be there only with it.
    const other = new Map(files).set('word-0001.inkml', files.get('word-0001.inkml').replace(a, '2026-12-19T17:17:15.852Z'));
    await assert.rejects(readCaptureZip(storeZip([...other])), /sample time/);
    const missing = new Map(files).set('word-0001.inkml', files.get('word-0001.inkml')
        .replace(`\n    <timestamp xml:id="start" timeString="${a}"/>`, ''));
    await assert.rejects(readCaptureZip(storeZip([...missing])), /sample time/);
    const extra = new Map(files).set('word-0002.inkml', files.get('word-0002.inkml')
        .replace('    </traceFormat>\n', `    </traceFormat>\n    <timestamp xml:id="start" timeString="${a}"/>\n`));
    await assert.rejects(readCaptureZip(storeZip([...extra])), /sample time/);
    // A sample with its own InkML: the timestamp must match its times.
    const ink = read.samples[0];
    assert.throws(() => writeCaptureZip({ list: 'fr', samples: [{ ...ink, startedAt: undefined, endedAt: undefined }] }), /sample time/);
}

async function testGuides({ readCaptureZip, writeCaptureZip }, collection) {
    // The ruling ids copied into collection.mjs are the schema's.
    const schema = JSON.parse(readFileSync(new URL('../../../schema/ruling-ids.json', import.meta.url), 'utf8'));
    assert.deepEqual([...rulingIds], schema.ids, 'collection.mjs ruling ids match schema/ruling-ids.json');
    assert.ok(collection.samples.every(s => !('guides' in s)));
    const guides = { xHeight: 40, lineHeight: 153.85, baselineY: 107.7, unit: 'CSS px' };
    const samples = [{ ...collection.samples[0], guides }, collection.samples[1]];
    const zip = writeCaptureZip({ ...collection, samples });
    const manifest = JSON.parse((await unpack(zip)).get('manifest.json'));
    assert.deepEqual(Object.keys(manifest.samples[0]), ['id', 'file', 'prompt', 'corrected', 'pointerTypes', 'pressure', 'guides']);
    assert.deepEqual(manifest.samples[0].guides, guides);
    assert.ok(!('guides' in manifest.samples[1]));
    const read = await readCaptureZip(zip);
    assert.deepEqual(read.samples[0].guides, guides);
    assert.ok(!('guides' in read.samples[1]));
    // Rewriting keeps them; pad strokes take them too.
    assert.deepEqual(new Uint8Array(await writeCaptureZip(read).arrayBuffer()), new Uint8Array(await zip.arrayBuffer()));
    const pad = writeCaptureZip({ list: 'en', samples: [{ text: 'hi', guides, strokes: [{ pointerType: 'pen',
        points: [{ x: 0, y: 0, t: 0, pressure: 0.5 }] }] }] });
    assert.deepEqual((await readCaptureZip(pad)).samples[0].guides, guides);
    for (const bad of [{ unit: 'px' }, { xHeight: 0 }, { xHeight: -4 }, { lineHeight: NaN }, { xHeight: 200 },
        { baselineY: '107' }, { extra: 1 }]) {
        const one = [{ ...collection.samples[0], guides: { ...guides, ...bad } }];
        assert.throws(() => writeCaptureZip({ ...collection, samples: one }), /guides/, JSON.stringify(bad));
        const files = await unpack(zip);
        const edited = JSON.parse(files.get('manifest.json'));
        Object.assign(edited.samples[0].guides, bad);
        files.set('manifest.json', JSON.stringify(edited, null, 2) + '\n');
        await assert.rejects(readCaptureZip(storeZip([...files])), /guides/, JSON.stringify(bad));
    }
    // The paper behind the pad: optional, kept on read and rewrite, its
    // combinations checked.
    for (const paper of [{ paper: 'none' }, { paper: 'baseline', paperSize: 40 }, { paper: 'lines', paperSize: 40 },
        { paper: 'grid', paperSize: 30.24 }, { paper: 'seyes', paperSize: 30.24, margin: 2 }, { paper: 'seyes' },
        { paper: 'seyes', margin: 0 }, { paper: 'seyes', paperSize: 30.24, margin: 1, ruling: 'fr-seyes-2' },
        { paper: 'lines', paperSize: 40, ruling: 'de-lineatur-1' }, { paper: 'grid', paperSize: 53, ruling: 'cn-tianzige-14' }]) {
        const papered = { ...guides, ...paper };
        const one = writeCaptureZip({ ...collection, samples: [{ ...collection.samples[0], guides: papered },
            collection.samples[1]] });
        assert.deepEqual(JSON.parse((await unpack(one)).get('manifest.json')).samples[0].guides, papered);
        const back = await readCaptureZip(one);
        assert.deepEqual(back.samples[0].guides, papered, JSON.stringify(paper));
        assert.deepEqual(new Uint8Array(await writeCaptureZip(back).arrayBuffer()), new Uint8Array(await one.arrayBuffer()));
    }
    const seyes = { ...guides, paper: 'seyes', paperSize: 30.24, margin: 2 };
    for (const bad of [{ paper: 'dots' }, { paper: 1 }, { paper: null }, { paperSize: 0 }, { paperSize: '30' },
        { paperSize: Infinity }, { paperSize: 2e4 }, { margin: 4 }, { margin: -1 }, { margin: 1.5 }, { margin: '1' },
        { paper: 'none', paperSize: 30, margin: undefined }, { paper: 'grid', margin: 1, paperSize: undefined },
        { paper: undefined, paperSize: 30, margin: undefined }, { paper: undefined, paperSize: undefined, margin: 1 },
        { ruling: 'fr-seyes-9' }, { ruling: 1 }, { ruling: null }, { paper: 'none', paperSize: undefined, margin: undefined, ruling: 'fr-seyes-2' },
        { paper: undefined, paperSize: undefined, margin: undefined, ruling: 'fr-seyes-2' }]) {
        const value = Object.fromEntries(Object.entries({ ...seyes, ...bad }).filter(([, v]) => v !== undefined));
        const one = [{ ...collection.samples[0], guides: value }];
        assert.throws(() => writeCaptureZip({ ...collection, samples: one }), /guides/, JSON.stringify(bad));
        const files = await unpack(zip);
        const edited = JSON.parse(files.get('manifest.json'));
        edited.samples[0].guides = value;
        files.set('manifest.json', JSON.stringify(edited, null, 2) + '\n');
        await assert.rejects(readCaptureZip(storeZip([...files])), /guides/, JSON.stringify(bad));
    }
}

// A run drawn from the prompt pools: draw, per-sample prompt ids, categories
// and reading types, and a per-category breakdown in the run summary.
async function testDraw({ readCaptureZip, writeCaptureZip }, collection) {
    const draw = { pool: 'inkcommons-text-prompts', version: 2, sha256: 'a'.repeat(64), category: 'mixed',
        seed: 1729, count: 3, ids: ['w014', 'l001', 'n003'] };
    const model = { id: 'InkCommons/inkcommons-recognition-preview', revision: 'local' };
    const drawn = [{ promptId: 'w014', category: 'words', outputType: 'text' },
        { promptId: 'n003', category: 'numbers', outputType: 'number' }];
    const samples = collection.samples.map((s, i) => ({ ...s, ...drawn[i],
        reading: { text: s.text, errors: 0, cer: 0, model, outputType: drawn[i].outputType, decoding: {} } }));
    const run = { at: '2026-12-19T10:20:30.400Z', set: 'mixed', count: 2, skipped: 1, exact: 2, cer: 0,
        threshold: { exact: 0.7, cer: 0.1 }, low: false,
        categories: { words: { count: 1, exact: 1, cer: 0 }, numbers: { count: 1, exact: 1, cer: 0 } } };
    const zip = writeCaptureZip({ ...collection, draw, samples, run });
    const manifest = JSON.parse((await unpack(zip)).get('manifest.json'));
    assert.deepEqual(Object.keys(manifest), ['version', 'list', 'language', 'device', 'draw', 'units', 'contributor',
        'publishable', 'run', 'samples']);
    assert.deepEqual(manifest.draw, draw);
    assert.deepEqual(Object.keys(manifest.samples[1]), ['id', 'file', 'prompt', 'corrected', 'pointerTypes', 'pressure',
        'promptId', 'category', 'outputType', 'reading']);
    assert.deepEqual(Object.keys(manifest.run.categories), ['words', 'numbers']);
    const read = await readCaptureZip(zip);
    assert.deepEqual(read.draw, draw);
    assert.deepEqual(read.run, run);
    assert.deepEqual(read.samples.map(s => [s.promptId, s.category, s.outputType]),
        drawn.map(d => [d.promptId, d.category, d.outputType]));
    // Rewriting keeps them. A draw without per-sample ids is allowed (personal exports of old samples).
    assert.deepEqual(JSON.parse((await unpack(writeCaptureZip({ ...read }))).get('manifest.json')).draw, draw);
    writeCaptureZip({ ...collection, draw });
    for (const bad of [{ category: 'poems' }, { seed: -1 }, { seed: 2 ** 32 }, { count: 2 }, { ids: ['w014', 'w014', 'x'] },
        { sha256: 'abc' }, { pool: 'Pool!' }, { extra: 1 }]) {
        assert.throws(() => writeCaptureZip({ ...collection, draw: { ...draw, ...bad }, samples }), /draw/, JSON.stringify(bad));
    }
    const one = (sample, extra = {}) => writeCaptureZip({ ...collection, draw: { ...draw, ...extra }, samples: [sample] });
    for (const bad of [{ promptId: 'w999' }, { category: 'poems' }, { outputType: 'formula' }, { outputType: 'number' }]) {
        assert.throws(() => one({ ...samples[0], ...bad }), /drawn prompt/, JSON.stringify(bad));
    }
    const { promptId, ...partial } = samples[0];
    assert.throws(() => one(partial), /drawn prompt/);
    assert.throws(() => one(samples[1], { category: 'words' }), /drawn prompt/);
    assert.throws(() => writeCaptureZip({ ...collection, samples }), /drawn prompt/, 'prompt ids need a draw');
    assert.throws(() => writeCaptureZip({ ...collection, draw, samples: [samples[0], { ...samples[1], promptId: 'w014', category: 'words', outputType: 'text', reading: { ...samples[1].reading, outputType: 'text' } }] }), /drawn prompts/);
    for (const bad of [{ words: { count: 2, exact: 1, cer: 0 }, numbers: { count: 1, exact: 1, cer: 0 } },
        { words: { count: 1, exact: 1, cer: 0 } }, { words: { count: 1, exact: 2, cer: 0 }, numbers: { count: 1, exact: 1, cer: 0 } }]) {
        assert.throws(() => writeCaptureZip({ ...collection, draw, samples, run: { ...run, categories: bad } }), /run categories/);
    }
    // A version 1 manifest can't carry a draw.
    const files = await unpack(zip);
    const v1 = JSON.parse(files.get('manifest.json'));
    v1.version = 1;
    for (const k of ['contributor', 'publishable', 'run']) delete v1[k];
    for (const sample of v1.samples) delete sample.reading;
    files.set('manifest.json', JSON.stringify(v1, null, 2) + '\n');
    await assert.rejects(readCaptureZip(storeZip([...files])), /invalid capture manifest/);
}

// Minimal store-only ZIP helpers for crafting manifests in tests.
async function unpack(blob) {
    const bytes = new Uint8Array(await blob.arrayBuffer());
    const view = new DataView(bytes.buffer);
    const files = new Map();
    for (let at = 0; view.getUint32(at, true) === 0x04034b50;) {
        const size = view.getUint32(at + 18, true), length = view.getUint16(at + 26, true);
        const name = new TextDecoder().decode(bytes.subarray(at + 30, at + 30 + length));
        files.set(name, new TextDecoder().decode(bytes.subarray(at + 30 + length, at + 30 + length + size)));
        at += 30 + length + size;
    }
    return files;
}

// The same layout as the writer, so only the edited manifest can fail.
function storeZip(files) {
    const encoder = new TextEncoder();
    const crc32 = bytes => {
        let crc = 0xffffffff;
        for (const byte of bytes) {
            crc ^= byte;
            for (let i = 0; i < 8; i++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
        }
        return ~crc >>> 0;
    };
    const parts = [], central = [];
    let offset = 0;
    for (const [filename, text] of files) {
        const name = encoder.encode(filename), data = encoder.encode(text);
        const local = new DataView(new ArrayBuffer(30));
        local.setUint32(0, 0x04034b50, true);
        local.setUint16(4, 10, true);
        local.setUint16(12, 0x21, true);
        local.setUint32(14, crc32(data), true);
        local.setUint32(18, data.length, true);
        local.setUint32(22, data.length, true);
        local.setUint16(26, name.length, true);
        const record = new DataView(new ArrayBuffer(46));
        record.setUint32(0, 0x02014b50, true);
        record.setUint16(4, 10, true);
        new Uint8Array(record.buffer, 6).set(new Uint8Array(local.buffer, 4));
        record.setUint32(42, offset, true);
        parts.push(new Uint8Array(local.buffer), name, data);
        central.push(new Uint8Array(record.buffer), name);
        offset += 30 + name.length + data.length;
    }
    const size = central.reduce((n, part) => n + part.length, 0);
    const end = new DataView(new ArrayBuffer(22));
    end.setUint32(0, 0x06054b50, true);
    end.setUint16(8, files.length, true);
    end.setUint16(10, files.length, true);
    end.setUint32(12, size, true);
    end.setUint32(16, offset, true);
    return new Uint8Array(Buffer.concat([...parts, ...central, new Uint8Array(end.buffer)]));
}
