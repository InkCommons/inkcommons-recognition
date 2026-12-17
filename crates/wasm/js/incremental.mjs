import assert from 'node:assert/strict';
import { mock } from 'node:test';

const empty = { x: [], y: [] };
const first = {
    x: new Float32Array([0, 0, 1]), y: [0, 1, 1],
    t: [0, 1, 2], pressure: [null, 0.4, 0.7],
};
const dot = { x: [1], y: [0] };

async function closed(session) {
    await assert.rejects(session.addStroke(dot), /disposed/);
    await assert.rejects(session.undo(), /disposed/);
    await assert.rejects(session.preview(), /disposed/);
    await assert.rejects(session.finish(), /disposed/);
    session.dispose(); // safe in finally, including after a failed finish
}

export async function testSessions(reader, constrained) {
    const ink = [[], [{ x: 0, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }], [{ x: 1, y: 0 }]];
    const options = { languages: ['de', 'EN'], maxCandidates: 2 };
    const session = await reader.createSession(options);
    const other = await reader.createSession({ greedy: true });
    assert.equal(await session.undo(), false);
    await session.addStroke(empty);
    await assert.rejects(session.preview(), /no points/);
    await other.addStroke(dot);
    for (const [i, stroke] of [first, dot].entries()) {
        await session.addStroke(stroke);
        const prefix = ink.slice(0, i + 2);
        const greedy = await reader.recognize(prefix, { ...options, greedy: true });
        const preview = await session.preview();
        assert.deepEqual(preview, { ...greedy, partial: true });
        assert.deepEqual(await session.preview(), preview);
    }
    for (const bad of [{ y: [] }, { x: [Infinity] }, { pressure: [1, 2] }, { t: [NaN] }]) {
        await assert.rejects(session.addStroke({ ...dot, ...bad }));
    }
    assert.deepEqual(await session.finish(), await reader.recognize(ink, options));
    await closed(session);
    assert.deepEqual(await other.finish(), await reader.recognize([ink[2]], { greedy: true }));

    const edited = await reader.createSession();
    await edited.addStroke(first);
    await edited.addStroke(dot);
    await edited.preview();
    assert.equal(await edited.undo(), true);
    assert.deepEqual(await edited.finish(), await reader.recognize([ink[1]]));

    const zero = await reader.createSession({ maxCandidates: 0 });
    await zero.addStroke(first);
    assert.deepEqual((await zero.preview()).candidates, []);
    assert.deepEqual((await zero.finish()).candidates, []);

    await assert.rejects(constrained.createSession({ greedy: true }), /greedy/);
    for (const preview of [true, false]) {
        const line = await constrained.createSession();
        await line.addStroke(first);
        await line.addStroke(dot);
        if (preview) {
            const greedy = await reader.recognize(ink.slice(1), { greedy: true });
            assert.deepEqual(await line.preview(), { ...greedy, partial: true });
        }
        assert.deepEqual(await line.finish(), await constrained.recognize(ink.slice(1)));
    }

    const abandoned = await reader.createSession();
    await abandoned.addStroke(dot);
    abandoned.dispose();
    await closed(abandoned);
    const failed = await reader.createSession();
    await assert.rejects(failed.finish(), /no points/);
    await closed(failed);
}

// Bypass the wrapper's closed flag to exercise actual stale Wasm handles.
export function testHandles(module, { weights, alphabet }) {
    const api = new WebAssembly.Instance(module).exports;
    function write(bytes) {
        const ptr = api.reserve(bytes.length);
        new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
    }
    function read() {
        return new TextDecoder().decode(new Uint8Array(api.memory.buffer, api.output_ptr(), api.output_len()));
    }
    function create() {
        write(Buffer.from('{}'));
        assert.equal(api.session_create(), 0);
        return JSON.parse(read());
    }
    write(Buffer.concat([weights, alphabet]));
    assert.equal(api.load(weights.length, alphabet.length, 0), 0);
    const old = create();
    assert.equal(api.session_dispose(old), 0);
    const current = create();
    assert.notEqual(current, old);
    for (const id of [old, 0, 0xffffffff]) {
        assert.equal(api.session_undo(id), 1);
        assert.match(read(), /disposed/);
    }
    assert.equal(api.session_finish(current), 1);
    assert.match(read(), /no points/);
    assert.equal(api.session_dispose(current), 1);
    assert.match(read(), /disposed/);

    assert.equal(api.writer_create(7), 0);
    const first = JSON.parse(read());
    assert.equal(api.writer_reset(first), 0);
    const reset = JSON.parse(read());
    assert.notEqual(reset, first);
    assert.equal(api.writer_update(first), 1);
    assert.match(read(), /disposed/);
    assert.equal(api.writer_export(reset), 0);
    const saved = new Uint8Array(api.memory.buffer, api.output_ptr(), api.output_len()).slice();
    write(saved);
    assert.equal(api.writer_import(reset), 0);
    const imported = JSON.parse(read());
    assert.notEqual(imported, reset);
    assert.equal(api.writer_export(reset), 1);
    assert.match(read(), /disposed/);
    assert.equal(api.writer_dispose(imported), 0);
    for (let i = 0; i < 4; i++) assert.equal(api.writer_create(7), 0);
    assert.equal(api.writer_create(7), 1);
    for (const id of [first, reset, imported, 0, 0xffffffff]) {
        for (const op of ['add', 'update', 'recognize', 'undo', 'reset', 'import', 'export', 'dispose']) {
            assert.equal(api['writer_' + op](id), 1);
            assert.match(read(), /disposed/);
        }
    }
}

export async function testMemory(reader) {
    async function cycle() {
        for (const finish of [false, true]) {
            const line = await reader.createSession();
            await line.addStroke(first);
            await line.preview();
            if (finish) await line.finish();
            line.dispose();
        }
    }
    for (let i = 0; i < 16; i++) await cycle();
    // Linear memory cannot shrink. Reuse the warmed pages for 2,048 sessions.
    const baseline = reader.memoryBytes;
    for (let i = 0; i < 1024; i++) await cycle();
    assert.equal(reader.memoryBytes, baseline);
    console.log('Incremental recognition passed, stable Wasm memory in bytes', baseline);
}

export function testDebounce(debouncePreview) {
    mock.timers.enable({ apis: ['setTimeout'] });
    try {
        let calls = 0;
        const timer = debouncePreview(() => calls++);
        timer.schedule();
        mock.timers.tick(74);
        assert.equal(calls, 0);
        mock.timers.tick(1);
        assert.equal(calls, 1);
        for (let i = 0; i < 5; i++) {
            timer.schedule();
            assert.equal(calls, 1);
            mock.timers.tick(50);
        }
        assert.equal(calls, 2);
        timer.schedule();
        timer.cancel();
        mock.timers.tick(500);
        assert.equal(calls, 2);
    } finally {
        mock.timers.reset();
    }
}
