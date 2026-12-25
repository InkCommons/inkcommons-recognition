const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });
// 116 + 4 × (2 × 64 + 1) × 256 classes (ADR 0018, ADR 0028).
export const MAX_ADAPTER_BYTES = 132212;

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

function receive(api, status, binary = false) {
    const bytes = new Uint8Array(api.memory.buffer, api.output_ptr() >>> 0, api.output_len());
    if (binary && !status) return bytes.slice();
    const text = decoder.decode(bytes);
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

function channels({ x, y, t, pressure }) {
    return {
        x: numbers(x), y: numbers(y),
        t: numbers(t, true), pressure: numbers(pressure, true),
    };
}

export const OUTPUT_TYPES = Object.freeze(['auto', 'text', 'number', 'alphanumeric', 'inline-math']);

// Test-time augmentation of the final reading (ADR 0053): off, or 3 or 5
// readings of the line pooled. Previews never use it.
function ttaOption(tta) {
    if (tta === undefined || tta === null || tta === 'off') return undefined;
    if (typeof tta !== 'object' || Object.keys(tta).some(k => k !== 'variants')
        || ![1, 3, 5].includes(tta.variants)) {
        throw new TypeError("tta must be 'off' or { variants: 1, 3 or 5 }");
    }
    return tta.variants === 1 ? undefined : { variants: tta.variants };
}

function sessionOptions({
    languages, maxCandidates, greedy, beamWidth, lmOrder, lmWeight, wordBonus, charBonus, markOrder,
    outputType, tta,
} = {}) {
    if (markOrder !== undefined && !['off', 'strokes', 'split'].includes(markOrder)) {
        throw new TypeError('markOrder must be off, strokes or split');
    }
    if (outputType !== undefined && !OUTPUT_TYPES.includes(outputType)) {
        throw new TypeError(`outputType must be one of ${OUTPUT_TYPES.join(', ')}`);
    }
    const numeric = { maxCandidates, beamWidth, lmOrder, lmWeight, wordBonus, charBonus };
    // JSON.stringify would turn NaN and infinities into null (an omitted option in Rust).
    for (const [key, value] of Object.entries(numeric)) {
        if (value !== undefined && !Number.isFinite(value)) throw new TypeError(`${key} must be finite`);
    }
    if (lmWeight < 0) throw new RangeError('lmWeight must be nonnegative');
    return { languages, greedy, markOrder, outputType, ...numeric, tta: ttaOption(tta) };
}

// Result v1 has no field for the output type (ADR 0026). Record it on the
// object without serialising it, so JSON.stringify stays a valid v1 result.
function tagged(result, outputType = 'auto') {
    return Object.defineProperty(result, 'outputType', { value: outputType, enumerable: false });
}

function flatten(strokes, limit = Infinity) {
    const flat = { x: [], y: [], t: [], pressure: [], offsets: [0] };
    for (const stroke of strokes) {
        if (flat.x.length + stroke.length > limit) throw new RangeError('too many points');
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

function confirmed(ink, text) {
    if (typeof text !== 'string' || text.length > 128) throw new TypeError('invalid target');
    let input;
    if (typeof ink === 'string') {
        if (ink.length > 524288) throw new RangeError('writer request too large');
        input = { inkml: ink };
    } else {
        if (Array.isArray(ink)) {
            if (ink.length > 256) throw new RangeError('too many strokes');
            ink = flatten(ink, 8192);
        }
        if (ink.offsets.length > 257 || [ink.x, ink.y, ink.t, ink.pressure].some(a => a?.length > 8192)) {
            throw new RangeError('writer sample too large');
        }
        input = { flat: { ...channels(ink), offsets: numbers(ink.offsets) } };
    }
    const bytes = encoder.encode(JSON.stringify({ ink: input, text }));
    if (bytes.length > 524288) throw new RangeError('writer request too large');
    return bytes;
}

/** Instantiate an independent, local recognizer from caller-owned bytes. */
export async function createRecognizer(wasm, { weights, alphabet, lexicon, lm, mathLm }) {
    // Memory layout: weights, alphabet, lexicon, maths LM, then the LM.
    const parts = [weights, alphabet];
    if (lexicon !== undefined) parts.push(lexicon);
    if (mathLm !== undefined) parts.push(mathLm);
    if (lm !== undefined) parts.push(lm);
    if (parts.some(p => !(p instanceof Uint8Array) || !p.byteLength)) {
        throw new TypeError('expected nonempty Uint8Array model files');
    }
    const module = wasm instanceof WebAssembly.Module ? wasm : await WebAssembly.compile(wasm);
    const api = new WebAssembly.Instance(module).exports;
    send(api, parts);
    receive(api, api.load(weights.length, alphabet.length, lexicon?.length ?? 0, mathLm?.length ?? 0));

    function call(method, id, input) {
        if (input) send(api, [encoder.encode(JSON.stringify(input))]);
        return receive(api, method(id));
    }

    // Run the stages one call at a time and time each call (ADR 0029).
    function traced(input) {
        const timings = {};
        const start = performance.now();
        let last = start;
        const lap = name => {
            const now = performance.now();
            timings[name] = now - last;
            last = now;
        };
        // A failed stage releases the run in Rust; the next start replaces any other.
        call(api.debug_start, 0, input);
        lap('request');
        for (let stage; (stage = call(api.debug_step, 0)) !== undefined;) lap(stage);
        const { result, debug } = call(api.debug_finish, 0);
        lap('serialize');
        timings.total = last - start;
        debug.timings = timings;
        return Object.defineProperty(result, 'debug', { value: debug, enumerable: false });
    }

    function batch(method, handle, debuggable = false) {
        async function request(ink, options = {}) {
            const { signal, debug = false } = options;
            if (typeof debug !== 'boolean') throw new TypeError('debug must be a boolean');
            if (debug && !debuggable) throw new TypeError('debug is only available on the base reader');
            signal?.throwIfAborted();
            const settings = sessionOptions(options);
            const input = { ink, ...settings };
            const result = tagged(debug ? traced(input) : call(method, handle(), input), settings.outputType);
            signal?.throwIfAborted();
            return result;
        }
        async function recognizeFlat(ink, options) {
            const flat = { ...channels(ink), offsets: numbers(ink.offsets) };
            return request({ flat }, options);
        }
        return {
            async recognize(strokes, options) {
                options?.signal?.throwIfAborted();
                return recognizeFlat(flatten(strokes), options);
            },
            recognizeFlat,
            recognizeInkML(xml, options) { return request({ inkml: xml }, options); },
        };
    }

    return {
        ...batch(api.recognize, () => 0, true),
        /**
         * Split the ink into text lines, top to bottom, and read each line
         * with the same options: `{ version, lines: [{ strokes, box, slope,
         * result }], text }`, where `strokes` are page stroke indices,
         * `box` is `[minX, minY, maxX, maxY]` and `text` joins the best
         * reading of each line with "\n". One line reads like `recognize`.
         */
        async recognizeMultiline(strokes, options = {}) {
            const { signal } = options;
            signal?.throwIfAborted();
            const settings = sessionOptions(options);
            const flat = flatten(strokes);
            const reply = call(api.recognize_multiline, 0,
                { ink: { flat: { ...channels(flat), offsets: numbers(flat.offsets) } }, ...settings });
            for (const line of reply.lines) tagged(line.result, settings.outputType);
            signal?.throwIfAborted();
            return reply;
        },
        async rebuildAdapter(samples, {
            seed = 1729, epochs = 1, learningRate = 0.003, holdout,
            returnAdapter = false, onProgress, signal,
        } = {}) {
            signal?.throwIfAborted();
            if (!Array.isArray(samples) || samples.length > 256 ||
                !Number.isInteger(seed) || !Number.isInteger(epochs) ||
                !Number.isFinite(learningRate) || (holdout !== undefined && !Number.isInteger(holdout)) ||
                typeof returnAdapter !== 'boolean') throw new TypeError('invalid rebuild options or list');
            const indices = [];
            for (let i = 0; i < samples.length; i++) {
                if (!samples[i].excluded) indices.push(i);
            }
            const id = call(api.rebuild_create, indices.length, { seed, epochs, learningRate, holdout });
            try {
                // Snapshot the collection before progress callbacks or yielding.
                for (const i of indices) {
                    const { ink, text } = samples[i];
                    send(api, [confirmed(ink, text)]);
                    call(api.rebuild_add, id);
                }
                let lastYield = performance.now();
                for (;;) {
                    signal?.throwIfAborted();
                    const step = call(api.rebuild_step, id);
                    onProgress?.({ ...step, index: indices[step.index] });
                    signal?.throwIfAborted();
                    // Yield a task so worker messages and timers can abort a run.
                    if (performance.now() - lastYield >= 25) {
                        await new Promise(resolve => setTimeout(resolve, 0));
                        lastYield = performance.now();
                        signal?.throwIfAborted();
                    }
                    if (step.completed === step.total) break;
                }
                const report = call(api.rebuild_report, id);
                report.holdout = report.holdout.map(i => indices[i]);
                if (returnAdapter) report.adapter = receive(api, api.rebuild_export(id), true);
                return report;
            } finally {
                call(api.rebuild_dispose, id);
            }
        },
        async createAdapter({ seed = 1729 } = {}) {
            if (!Number.isInteger(seed) || seed < 0 || seed > 0xffffffff) throw new RangeError('invalid seed');
            let id = call(api.writer_create, seed);
            const hash = receive(api, api.writer_base_hash(id), true);
            const baseHash = Array.from(hash, b => b.toString(16).padStart(2, '0')).join('');
            return {
                ...batch(api.writer_recognize, () => id),
                get baseHash() { return baseHash; },
                async addConfirmed(ink, text) {
                    send(api, [confirmed(ink, text)]);
                    call(api.writer_add, id);
                },
                async update() { return call(api.writer_update, id); },
                async undo() { return call(api.writer_undo, id); },
                async reset() { id = call(api.writer_reset, id); },
                async exportBytes() { return receive(api, api.writer_export(id), true); },
                async importBytes(bytes) {
                    if (!(bytes instanceof Uint8Array) || bytes.length > MAX_ADAPTER_BYTES) {
                        throw new TypeError('expected writer adapter bytes');
                    }
                    send(api, [bytes]);
                    id = call(api.writer_import, id);
                },
                dispose() {
                    if (id) call(api.writer_dispose, id);
                    id = 0;
                },
            };
        },
        async createSession(options) {
            if (options?.debug !== undefined) throw new TypeError('debug is only available on batch requests');
            const settings = sessionOptions(options);
            const { outputType } = settings;
            let id = call(api.session_create, 0, settings);
            return {
                async addStroke(stroke) {
                    const flat = channels(stroke);
                    flat.offsets = [0, flat.x.length];
                    call(api.session_add, id, flat);
                },
                async undo() { return call(api.session_undo, id); },
                async preview() { return tagged(call(api.session_preview, id), outputType); },
                async finish() {
                    try { return tagged(call(api.session_finish, id), outputType); }
                    finally { id = 0; }
                },
                dispose() {
                    if (id) call(api.session_dispose, id);
                    id = 0;
                },
            };
        },
        // Page analysis and page editing (ADR 0013, ADR 0050), present when
        // the module exports them, as the packaged recognizer.wasm does.
        ...(api.page_open && {
            async analyzePage(strokes, options = {}) {
                options.signal?.throwIfAborted();
                return call(api.analyze_page, 0, pageRequest(strokes, options, false));
            },
            async openPage({ languages, maxCandidates } = {}) {
                if (maxCandidates !== undefined && !(Number.isInteger(maxCandidates) && maxCandidates >= 0)) {
                    throw new TypeError('maxCandidates must be a nonnegative integer');
                }
                call(api.page_open, 0, { languages, maxCandidates });
                const edit = method => async (strokes, options = {}) => {
                    options.signal?.throwIfAborted();
                    const { revision } = options;
                    if (!Number.isSafeInteger(revision) || revision < 1) {
                        throw new TypeError('revision must be a positive integer');
                    }
                    const reply = call(method, 0, { revision, ...pageRequest(strokes, options, true) });
                    options.signal?.throwIfAborted();
                    return reply;
                };
                return { preview: edit(api.page_preview), update: edit(api.page_update) };
            },
        }),
        get memoryBytes() { return api.memory.buffer.byteLength; },
    };
}

function strokeIds(ids, count) {
    if (!Array.isArray(ids) || ids.length !== count ||
        ids.some(id => !Number.isSafeInteger(id) || id < 0)) {
        throw new TypeError('expected one nonnegative integer ID per stroke');
    }
    return ids;
}

function pageRequest(strokes, { ids, ruling, overrides = [] }, idsRequired) {
    const flat = flatten(strokes);
    const request = { flat: { ...channels(flat), offsets: flat.offsets } };
    if (ids !== undefined || idsRequired) request.ids = strokeIds(ids, strokes.length);
    if (ruling != null) {
        const { origin, slope, spacing } = ruling;
        if (!Array.isArray(origin) || origin.length !== 2 ||
            ![...origin, slope, spacing].every(Number.isFinite)) {
            throw new TypeError('ruling needs a finite origin [x, y], slope and spacing');
        }
        request.ruling = { origin, slope, spacing };
    }
    if (!Array.isArray(overrides)) throw new TypeError('overrides must be an array');
    request.overrides = overrides;
    return request;
}

/** Schedule a preview after quiet or at the deadline, whichever comes first. */
export function debouncePreview(callback, delay = 75, maxWait = 250) {
    let quiet, deadline;
    function cancel() {
        clearTimeout(quiet);
        clearTimeout(deadline);
        deadline = undefined;
    }
    function run() {
        cancel();
        callback();
    }
    function schedule() {
        clearTimeout(quiet);
        quiet = setTimeout(run, delay);
        deadline ??= setTimeout(run, maxWait);
    }
    return { schedule, cancel };
}
