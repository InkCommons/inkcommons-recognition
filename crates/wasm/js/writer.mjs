import assert from 'node:assert/strict';

export async function testAdapters(reader, constrained, { strokes, flat, xml }) {
    const base = await reader.recognize(strokes);
    for (const seed of [-1, 0.1, 2 ** 32]) await assert.rejects(reader.createAdapter({ seed }));
    const writer = await reader.createAdapter({ seed: 7 });
    const other = await reader.createAdapter({ seed: 7 });
    const initial = await writer.exportBytes();
    assert.ok(initial instanceof Uint8Array);
    assert.deepEqual(await writer.recognizeFlat(flat), base);
    assert.equal(await writer.undo(), false);
    for (const [ink, text] of [
        [flat, ''], [flat, 'é'.repeat(65)], [flat, 'b'], [flat, 'aaaaaa'],
        [[], 'a'], [Array(257).fill([]), 'a'], ['x'.repeat(524289), 'a'],
        [{ ...flat, y: [NaN] }, 'a'], [{ ...flat, x: new Float32Array(8193) }, 'a'],
        ['<ink><trace>0 0, 1000 1</trace></ink>', 'a'],
    ]) await assert.rejects(writer.addConfirmed(ink, text));
    await assert.rejects(writer.update(), /no confirmed/);

    // Embedded annotations are never a source of supervision.
    const annotated = xml.replace('<ink>', '<ink><annotation type="truth">b</annotation>');
    await writer.addConfirmed(annotated, 'é');
    await other.addConfirmed(strokes, 'é');
    assert.deepEqual(await writer.recognize(strokes), base);
    const step = await writer.update();
    assert.equal(step.step, 1);
    assert.ok(step.frames > 0 && Number.isFinite(step.loss));
    const adapted = await writer.recognizeInkML(xml);
    assert.notDeepEqual(adapted.candidates, base.candidates);
    assert.deepEqual(await reader.recognize(strokes), base);
    assert.deepEqual(await other.recognizeFlat(flat), base);
    assert.deepEqual(await other.update(), step);
    const saved = await writer.exportBytes();
    assert.deepEqual(await other.exportBytes(), saved);
    await writer.addConfirmed(flat, 'aa');
    await writer.update();
    assert.equal(await writer.undo(), true);
    assert.deepEqual(await writer.exportBytes(), saved);
    assert.equal(await writer.undo(), false);

    await writer.addConfirmed(strokes, 'a');
    await writer.reset();
    await assert.rejects(writer.update(), /no confirmed/);
    assert.deepEqual(await writer.recognize(strokes), base);
    assert.deepEqual(await writer.exportBytes(), initial);
    await writer.importBytes(saved);
    assert.deepEqual(await writer.recognizeFlat(flat), adapted);
    const damaged = saved.slice();
    damaged[50] ^= 1;
    for (const bad of [damaged, saved.subarray(1), new Uint8Array(65097), []]) {
        await assert.rejects(writer.importBytes(bad));
        assert.deepEqual(await writer.exportBytes(), saved);
    }
    const dictionary = await constrained.createAdapter();
    await dictionary.importBytes(saved);
    await assert.rejects(dictionary.recognize(strokes, { greedy: true }), /greedy/);
    assert.equal((await dictionary.recognize(strokes, { maxCandidates: 1 })).candidates.length, 1);
    dictionary.dispose();
    writer.dispose();
    writer.dispose();
    for (const call of [writer.update, writer.undo, writer.reset, writer.exportBytes,
        () => writer.importBytes(saved), () => writer.recognize(strokes),
        () => writer.addConfirmed(flat, 'a')]) await assert.rejects(call(), /disposed/);
    assert.deepEqual(await other.recognize(strokes), adapted);
    await other.reset();
    for (let i = 0; i < 28; i++) await other.addConfirmed(flat, i % 2 ? 'é' : 'a');
    await assert.rejects(other.addConfirmed(flat, 'a'), /limit/);
    for (let step = 1; step <= 100; step++) {
        if (step > 28) await other.addConfirmed(flat, 'a');
        assert.equal((await other.update()).step, step);
    }
    await assert.rejects(other.addConfirmed(strokes, 'é'), /limit/);
    other.dispose();
}
