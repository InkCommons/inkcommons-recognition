import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';

export async function testAdapters(reader, constrained, { strokes, flat, xml, weights }, persistence) {
    const base = await reader.recognize(strokes);
    for (const seed of [-1, 0.1, 2 ** 32]) await assert.rejects(reader.createAdapter({ seed }));
    const writer = await reader.createAdapter({ seed: 7 });
    const other = await reader.createAdapter({ seed: 7 });
    const initial = await writer.exportBytes();
    assert.ok(initial instanceof Uint8Array);
    assert.equal(writer.baseHash, createHash('sha256').update(Uint8Array.from(weights)).digest('hex'));
    assert.equal(Buffer.from(initial.subarray(8, 40)).toString('hex'), writer.baseHash);
    assert.equal(initial.length, 116 + 4 * 5 * 3);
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
    const file = await persistence.exportAdapterFile(writer);
    assert.equal(file.name, 'writer.icwa');
    assert.equal(file.type, 'application/vnd.inkcommons.writer-adapter');
    assert.deepEqual(new Uint8Array(await file.arrayBuffer()), saved);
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
    await persistence.importAdapterFile(writer, file);
    assert.deepEqual(await writer.recognizeFlat(flat), adapted);
    const oversized = new Blob([new Uint8Array(132213)]);
    oversized.arrayBuffer = assert.fail;
    await assert.rejects(persistence.importAdapterFile(writer, oversized), RangeError);
    const damaged = saved.slice();
    damaged[84] ^= 1;
    const unknown = saved.slice();
    unknown[4] = 2;
    await assert.rejects(persistence.importAdapterFile(writer, new Blob([unknown])), /version/);
    for (const bad of [damaged, saved.subarray(1), new Uint8Array(132213), []]) {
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

export async function testRebuild(reader, { flat, strokes, xml }) {
    const samples = Array.from({ length: 24 }, (_, i) => ({
        ink: xml.replace('1 1', (1 + i/100) + ' 1'), text: 'éé',
    }));
    const settings = { epochs: 5, learningRate: 0.01 };
    const before = await reader.recognize(strokes);
    const progress = [];
    const result = await reader.rebuildAdapter(samples, { ...settings, onProgress: p => progress.push(p) });
    assert.equal('adapter' in result, false);
    assert.equal(result.training, 19);
    assert.equal(result.updates, 95);
    assert.deepEqual(result.holdout, [1, 3, 5, 13, 21]);
    assert.deepEqual(result.base, { exactMatches: 0, exactMatchRate: 0, characters: 10, edits: 10, cer: 1 });
    assert.deepEqual(result.rebuilt, { ...result.base, edits: 5, cer: 0.5 });
    assert.equal(progress.length, 100);
    for (const [i, step] of progress.entries()) {
        assert.equal(step.completed, i+1);
        assert.equal(step.total, 100);
        assert.equal(step.evaluating, i >= 95);
        assert.equal(step.evaluating, result.holdout.includes(step.index));
    }

    const run = (list, options = {}) => reader.rebuildAdapter(list,
        { ...settings, returnAdapter: true, ...options });
    const { adapter, ...report } = await run(samples);
    assert.deepEqual(report, result);
    assert.ok(adapter instanceof Uint8Array);
    const changed = samples.map((s, i) => result.holdout.includes(i) ? { ...s, text: 'a' } : s);
    const excluded = await run([{ ink: [], text: '?', excluded: true }, ...changed]);
    assert.deepEqual(excluded.adapter, adapter);
    assert.deepEqual(excluded.holdout, result.holdout.map(i => i + 1));
    assert.equal(excluded.base.exactMatchRate, 1);
    assert.notDeepEqual((await run(samples, { seed: 27 })).holdout, result.holdout);
    assert.notDeepEqual((await run(samples, { learningRate: 0.001 })).adapter, adapter);
    const writer = await reader.createAdapter();
    await writer.importBytes(adapter);
    const saved = await writer.exportBytes();
    assert.deepEqual(saved, adapter);

    const small = [{ ink: flat, text: 'a' }, ...samples.slice(1, 6)];
    const all = await run(small, { epochs: 1, learningRate: 0.003, holdout: 0 });
    assert.deepEqual([all.holdout, all.base, all.rebuilt], [[], null, null]);
    const online = await reader.createAdapter();
    for (const { ink, text } of small) await online.addConfirmed(ink, text);
    for (const _ of small) await online.update();
    assert.deepEqual(all.adapter, await online.exportBytes());
    online.dispose();

    for (const options of [{ seed: -1 }, { holdout: 24 }, { holdout: NaN }, { epochs: 0 },
        { epochs: 6 }, { learningRate: -1 }, { learningRate: Infinity }, { returnAdapter: 'yes' }]) {
        await assert.rejects(run(samples, options));
    }
    for (const list of [[], [small[0]], Array(257).fill(small[0]), [small[0], { ink: xml, text: 'a' }],
        [small[0], { ink: strokes, text: 'é' }], [...small, { ink: xml, text: '?' }]]) {
        await assert.rejects(run(list));
    }
    await assert.rejects(run(samples, { signal: AbortSignal.abort() }), { name: 'AbortError' });
    const controller = new AbortController();
    await assert.rejects(run(samples, { signal: controller.signal, onProgress(step) {
        if (step.evaluating) controller.abort();
    } }), { name: 'AbortError' });
    await assert.rejects(run(samples, { onProgress() { throw Error('stop'); } }), /stop/);
    assert.deepEqual((await run(samples)).adapter, adapter);
    assert.deepEqual(await reader.recognize(strokes), before);
    assert.deepEqual(await writer.exportBytes(), saved);
    writer.dispose();
}
