const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });

function send(api, parts) {
    const length = parts.reduce((n, part) => n + part.byteLength, 0);
    if (length > 0x7fffffff) throw new RangeError('input too large');
    const ptr = api.reserve(length) >>> 0;
    if (!ptr) throw new RangeError('cannot allocate input');
    // reserve and inference can both grow memory, detaching previous views.
    const dest = new Uint8Array(api.memory.buffer, ptr, length);
    let at = 0;
    for (const part of parts) {
        dest.set(part, at);
        at += part.byteLength;
    }
}

function receive(api, status) {
    const bytes = new Uint8Array(api.memory.buffer, api.output_ptr() >>> 0, api.output_len());
    const text = decoder.decode(bytes);
    if (status) throw new Error(text);
    return text;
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

function flatten(strokes) {
    const flat = { x: [], y: [], t: [], pressure: [], offsets: [0] };
    for (const stroke of strokes) {
        for (const p of stroke) {
            flat.x.push(p.x);
            flat.y.push(p.y);
            flat.t.push(p.t);
            flat.pressure.push(p.pressure);
        }
        flat.offsets.push(flat.x.length);
    }
    return flat;
}

/** Instantiate an independent, local recognizer from caller-owned bytes. */
export async function createRecognizer(wasm, { weights, alphabet, lexicon, lm }) {
    const parts = [weights, alphabet];
    if (lexicon !== undefined) parts.push(lexicon);
    if (lm !== undefined) parts.push(lm);
    if (parts.some(p => !(p instanceof Uint8Array) || !p.byteLength)) {
        throw new TypeError('expected nonempty Uint8Array model files');
    }
    const module = wasm instanceof WebAssembly.Module ? wasm : await WebAssembly.compile(wasm);
    const api = new WebAssembly.Instance(module).exports;
    send(api, parts);
    receive(api, api.load(weights.length, alphabet.length, lexicon?.length ?? 0));

    async function request(ink, { languages, maxCandidates, greedy, signal } = {}) {
        signal?.throwIfAborted();
        const bytes = encoder.encode(JSON.stringify({ ink, languages, maxCandidates, greedy }));
        send(api, [bytes]);
        const result = JSON.parse(receive(api, api.recognize()));
        signal?.throwIfAborted();
        return result;
    }

    async function recognizeFlat({ x, y, t, pressure, offsets }, options) {
        const flat = {
            x: numbers(x), y: numbers(y), offsets: numbers(offsets),
            t: numbers(t, true), pressure: numbers(pressure, true),
        };
        return request({ flat }, options);
    }

    return {
        async recognize(strokes, options) {
            options?.signal?.throwIfAborted();
            return recognizeFlat(flatten(strokes), options);
        },
        recognizeFlat,
        recognizeInkML(xml, options) { return request({ inkml: xml }, options); },
        get memoryBytes() { return api.memory.buffer.byteLength; },
    };
}
