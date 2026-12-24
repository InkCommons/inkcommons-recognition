// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true });
const MAX_REQUEST = 4 * 1024 * 1024;

/**
 * Instantiate a local, model-free graphometry module from supplied Wasm bytes.
 * No network or persistent storage is used. Calling with a timeUnit asserts
 * that each trace uses that unit and a consistent local clock; it is not inferred.
 */
export async function createGraphometry(wasm) {
    const module = wasm instanceof WebAssembly.Module ? wasm : await WebAssembly.compile(wasm);
    const api = new WebAssembly.Instance(module).exports;
    return {
        measure({ inkml, documentId, timeUnit } = {}) {
            if (typeof inkml !== 'string' || typeof documentId !== 'string') {
                throw new TypeError('Expected InkML and a document identifier');
            }
            if (timeUnit !== undefined && !['milliseconds', 'seconds'].includes(timeUnit)) {
                throw new TypeError('Unsupported time unit');
            }
            const bytes = encoder.encode(JSON.stringify({ inkml, document_id: documentId, time_unit: timeUnit }));
            if (bytes.length > MAX_REQUEST) throw new RangeError('Request too large');
            const ptr = api.graphometry_reserve(bytes.length) >>> 0;
            if (!ptr) throw new RangeError('Cannot allocate request');
            new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
            const status = api.graphometry_measure();
            const output = decoder.decode(new Uint8Array(api.memory.buffer, api.output_ptr() >>> 0, api.output_len()));
            if (status) throw new Error(output);
            return JSON.parse(output);
        },
    };
}
