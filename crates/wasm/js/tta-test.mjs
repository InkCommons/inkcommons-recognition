// Test-time augmentation of the final reading (ADR 0053): the Wasm option
// equals the evaluation kit's call (`inkrec batch --tta 3|5`) computed
// natively, sessions apply it only when finishing, and bad values reject.
import assert from 'node:assert/strict';
import { compare } from './parity.mjs';

async function session(reader, strokes, options) {
    const line = await reader.createSession(options);
    for (const stroke of strokes) {
        await line.addStroke({ x: stroke.map(p => p.x), y: stroke.map(p => p.y) });
    }
    return line;
}

export async function testTta(reader, scoring, strokes, late, tta) {
    let delta = 0;
    const reads = [[reader, strokes, 'plain'], [reader, late, 'marks'], [scoring, late, 'tuned']];
    for (const variants of [3, 5]) {
        const options = { maxCandidates: 3, tta: { variants } };
        for (const [r, ink, key] of reads) {
            const expected = tta[variants][key];
            const batch = await r.recognize(ink, options);
            delta = Math.max(delta, compare(batch, expected));
            for (let i = 1; i < batch.candidates.length; i++) {
                assert.ok(batch.candidates[i - 1].score >= batch.candidates[i].score);
            }
            // The preview stays plain and greedy; finish is the batch reading.
            const plain = await session(r, ink, { maxCandidates: 3 });
            const line = await session(r, ink, options);
            assert.deepEqual(await line.preview(), await plain.preview());
            assert.deepEqual(await line.finish(), batch);
            plain.dispose();
            const cold = await session(r, ink, options);
            assert.deepEqual(await cold.finish(), batch);
            const single = await r.recognizeMultiline(ink, options);
            assert.equal(single.lines.length, 1);
            assert.deepEqual(single.lines[0].result, batch);
        }
    }
    // The evaluation kit's lists are not all equal to the plain reading.
    const plain = await reader.recognize(late, { maxCandidates: 3 });
    assert.ok([3, 5].some(v => JSON.stringify(tta[v].marks) !== JSON.stringify(plain)));
    for (const off of ['off', null, { variants: 1 }]) {
        assert.deepEqual(await reader.recognize(late, { maxCandidates: 3, tta: off }), plain);
    }
    for (const bad of [{ variants: 4 }, { variants: '3' }, { variants: 3, pool: 8 }, 3, 'on', {}]) {
        await assert.rejects(reader.recognize(strokes, { tta: bad }), /tta/);
        await assert.rejects(reader.createSession({ tta: bad }), /tta/);
    }
    await assert.rejects(reader.recognize(strokes, { tta: { variants: 5 }, debug: true }), /tta/);
    return delta;
}
