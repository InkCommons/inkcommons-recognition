const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });

function send(api, bytes) {
    if (bytes.byteLength > 0x7fffffff) throw new RangeError('input too large');
    const ptr = api.reserve(bytes.byteLength) >>> 0;
    if (!ptr) throw new RangeError('cannot allocate input');
    // reserve and recognition can both grow memory, detaching earlier views.
    let at = 0;
    const dest = new Uint8Array(api.memory.buffer, ptr, bytes.byteLength);
    for (const part of bytes.parts) {
        dest.set(part, at);
        at += part.byteLength;
    }
}

function parts(...list) {
    return { parts: list, byteLength: list.reduce((n, p) => n + p.byteLength, 0) };
}

function receive(api, status) {
    const text = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr() >>> 0, api.output_len()));
    if (status) throw new Error(text);
    if (text) return JSON.parse(text);
}

function numbers(values, optional = false) {
    if (optional && values === undefined) return undefined;
    if (!Array.isArray(values) && !(ArrayBuffer.isView(values) && 'length' in values)) {
        throw new TypeError('expected an array of samples');
    }
    return Array.from(values, v => {
        if (optional && v == null) return null;
        if (!Number.isFinite(v)) throw new TypeError('expected finite samples');
        return v;
    });
}

function flat({ x, y, t, pressure, offsets }) {
    return {
        x: numbers(x), y: numbers(y), t: numbers(t, true), pressure: numbers(pressure, true),
        offsets: numbers(offsets),
    };
}

function flatten(strokes) {
    const out = { x: [], y: [], t: [], pressure: [], offsets: [0] };
    for (const stroke of strokes) {
        for (const p of stroke) {
            out.x.push(p.x);
            out.y.push(p.y);
            out.t.push(p.t);
            out.pressure.push(p.pressure);
        }
        out.offsets.push(out.x.length);
    }
    return out;
}

function settings({ maxCandidates, ruling } = {}) {
    if (maxCandidates !== undefined && !Number.isInteger(maxCandidates)) {
        throw new TypeError('maxCandidates must be an integer');
    }
    if (ruling !== undefined) {
        const { origin, slope, spacing } = ruling;
        if (![...(origin ?? []), slope, spacing].every(Number.isFinite) || origin.length !== 2) {
            throw new TypeError('invalid ruling');
        }
    }
    return { maxCandidates, ruling };
}

/**
 * Instantiate a local maths recogniser from caller-owned bytes: the pair and
 * context models of the M8.8 stroke model, with their alphabets.
 */
export async function createMathRecognizer(wasm, {
    pairs, pairsAlphabet, context, contextAlphabet,
    model = { id: 'inkcommons-math-stroke-model', version: 'local' },
}) {
    const files = [pairs, pairsAlphabet, context, contextAlphabet];
    if (files.some(p => !(p instanceof Uint8Array) || !p.byteLength)) {
        throw new TypeError('expected nonempty Uint8Array model files');
    }
    const module = wasm instanceof WebAssembly.Module ? wasm : await WebAssembly.compile(wasm);
    const api = new WebAssembly.Instance(module).exports;
    const id = encoder.encode(JSON.stringify({ id: model.id, version: model.version }));
    send(api, parts(...files, id));
    receive(api, api.load_math(pairs.length, pairsAlphabet.length, context.length, contextAlphabet.length));

    function call(method, ink, options = {}) {
        const { signal } = options;
        signal?.throwIfAborted();
        send(api, parts(encoder.encode(JSON.stringify({ flat: ink, ...settings(options) }))));
        const result = receive(api, method());
        signal?.throwIfAborted();
        return result;
    }

    return {
        /** Read all strokes, in writing order, as one maths region. */
        async recognize(strokes, options) { return call(api.recognize, flat(flatten(strokes)), options); },
        async recognizeFlat(ink, options) { return call(api.recognize, flat(ink), options); },
        /** Analyse a page and read each maths region found. */
        async recognizePage(strokes, options) { return call(api.recognize_page, flat(flatten(strokes)), options); },
        async recognizePageFlat(ink, options) { return call(api.recognize_page, flat(ink), options); },
        get memoryBytes() { return api.memory.buffer.byteLength; },
    };
}
