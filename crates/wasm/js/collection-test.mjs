import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';

const stroke = (pointerType, x) => ({ pointerType, points: [
    { x, y: 1, t: 101, pressure: 0.25 }, { x: 2, y: 4, t: 103.5, pressure: 0 },
] });
export const capture = { list: 'fr', device: 'phone', samples: [
    { prompt: 'été', text: 'été', strokes: [stroke('pen', -1.5),
        { pointerType: 'touch', points: [{ x: 3, y: -4, t: 106, pressure: 0.5 }] }] },
    { prompt: 'très', text: "cœur & <l'été> 🖋", strokes: [stroke('mouse', 1)] },
] };

export async function testCollection({ readCaptureZip, writeCaptureZip }, reader) {
    const file = writeCaptureZip(capture);
    assert.equal(file.type, 'application/zip');
    const bytes = new Uint8Array(await file.arrayBuffer());
    // Generated independently by recognition/capture/export.js at site d89eb2c.
    assert.equal(createHash('sha256').update(bytes).digest('hex'),
        'b8ebd3824fd6b35c0a788e6a50c31306134b67a03a735741be550dc2a65a4c4a');
    const collection = await readCaptureZip(file);
    const [first, second] = collection.samples;
    assert.equal(collection.language, 'fr');
    assert.equal(collection.device, 'phone');
    assert.deepEqual(first.pointerTypes, ['pen', 'touch']);
    assert.ok(first.ink.includes('<trace xml:id="t0">-1.5 1 0 0.25, 2 4 2.5 0</trace>'));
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
    for (const index of [8, 14, 30, 75, bytes.length - 30, bytes.length - 7]) {
        const bad = bytes.slice();
        bad[index] ^= 1;
        await assert.rejects(readCaptureZip(bad));
    }
}
