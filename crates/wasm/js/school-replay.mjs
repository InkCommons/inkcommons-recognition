const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });

/** Local, model-free school demonstrations. Pass only a confirmed reading. */
export async function createSchoolReplay(wasm) {
    const module = wasm instanceof WebAssembly.Module ? wasm : await WebAssembly.compile(wasm);
    const api = new WebAssembly.Instance(module).exports;
    return {
        async replay({ seed = '7', ...request }) {
            if (typeof seed !== 'string' || !/^\d+$/.test(seed)) {
                throw new TypeError('expected a decimal seed string');
            }
            const bytes = encoder.encode(JSON.stringify({ seed, ...request }, (_, v) => {
                if (typeof v === 'number' && !Number.isFinite(v)) throw new TypeError('expected finite numbers');
                return v;
            }));
            if (bytes.length > 0x7fffffff) throw new RangeError('input too large');
            const ptr = api.reserve(bytes.length) >>> 0;
            if (!ptr) throw new RangeError('cannot allocate input');
            new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
            const status = api.school_replay();
            const output = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr() >>> 0, api.output_len()));
            if (status) throw new Error(output);
            const demo = JSON.parse(output);
            // Preserve Cursive's ICgs sample order and detach from the next call.
            demo.points = new Float64Array(api.memory.buffer, api.points() >>> 0, 6 * api.point_count()).slice();
            return demo;
        },
    };
}
