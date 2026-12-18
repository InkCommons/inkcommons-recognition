// Debug runs (ADR 0029): Wasm agrees with native Rust, the result is
// unchanged, and the debug object stays off the serialised result v1.
import assert from 'node:assert/strict';

const STAGES = ['request', 'marks', 'preprocess', 'encode', 'decode', 'report', 'serialize', 'total'];

// Same structure, integers equal, floats within float32 libm differences.
function close(actual, expected, path = 'debug') {
    if (typeof expected === 'number' && typeof actual === 'number') {
        const tolerance = 1e-4 * Math.max(1, Math.abs(expected));
        assert.ok(Math.abs(actual - expected) <= tolerance, `${path}: ${actual} != ${expected}`);
        return Math.abs(actual - expected);
    }
    if (expected === null || typeof expected !== 'object') {
        assert.equal(actual, expected, path);
        return 0;
    }
    assert.equal(Array.isArray(actual), Array.isArray(expected), path);
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), path);
    let delta = 0;
    for (const key of Object.keys(expected)) {
        delta = Math.max(delta, close(actual[key], expected[key], `${path}.${key}`));
    }
    return delta;
}

export async function testDebug(reader, scoring, writer, strokes, late, expected) {
    let delta = 0;
    const cases = [
        [reader, strokes, {}, expected.plain],
        [scoring, strokes, {}, expected.tuned],
        [reader, late, {}, expected.marks],
    ];
    for (const [recognizer, ink, options, native] of cases) {
        const plain = await recognizer.recognize(ink, options);
        const read = await recognizer.recognize(ink, { ...options, debug: true });
        // The result is the plain one; debug and outputType are hidden.
        assert.deepEqual(read, plain);
        assert.equal(JSON.stringify(read), JSON.stringify(plain));
        assert.equal(read.outputType, 'auto');
        assert.ok(!Object.keys(read).includes('debug'));
        assert.equal(plain.debug, undefined);
        const { timings, ...debug } = read.debug;
        assert.deepEqual(Object.keys(timings), STAGES);
        assert.ok(Object.values(timings).every(ms => Number.isFinite(ms) && ms >= 0));
        delta = Math.max(delta, close(debug, native.debug));
        close(JSON.parse(JSON.stringify(read)), native.result, 'result');
    }
    // Every batch input form and the output type reach the debug run.
    const xml = await reader.recognize(strokes, { debug: true, outputType: 'number', maxCandidates: 2 });
    assert.equal(xml.debug.request.outputType, 'number');
    assert.equal(xml.debug.request.maxCandidates, 2);
    assert.equal(xml.outputType, 'number');
    const greedy = await reader.recognize(strokes, { debug: true, greedy: true });
    assert.equal(greedy.debug.request.decoder, 'greedy');
    await assert.rejects(reader.recognize(strokes, { debug: true, languages: ['es'] }), /language/);
    await assert.rejects(reader.recognize([], { debug: true }), /no points/);
    await assert.rejects(reader.recognize(strokes, { debug: 'yes' }), /debug/);
    await assert.rejects(writer.recognize(strokes, { debug: true }), /base reader/);
    await assert.rejects(reader.createSession({ debug: true }), /batch/);
    await assert.rejects(reader.recognize(strokes, { debug: true, signal: AbortSignal.abort() }),
        { name: 'AbortError' });
    // A failed run leaves nothing behind for the next one.
    assert.deepEqual(await reader.recognize(late, { debug: true }), await reader.recognize(late));
    return delta;
}
