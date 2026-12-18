import assert from 'node:assert/strict';

// Native and wasm32 math libraries can round activations differently:
// every `score` may differ by 1e-5, everything else must be equal.
function align(actual, expected, error) {
    if (Array.isArray(actual) && Array.isArray(expected)) {
        return actual.map((a, i) => align(a, expected[i], error));
    }
    if (actual && expected && typeof actual === 'object' && typeof expected === 'object') {
        return Object.fromEntries(Object.entries(actual).map(([key, value]) => {
            if (key === 'score' && typeof value === 'number' && typeof expected[key] === 'number') {
                error.max = Math.max(error.max, Math.abs(value - expected[key]));
                return [key, expected[key]];
            }
            return [key, align(value, expected[key], error)];
        }));
    }
    return actual;
}

/** Return the largest score difference after checking everything else. */
export function compareMath(actual, expected) {
    const error = { max: 0 };
    assert.deepEqual(align(actual, expected, error), expected);
    assert.ok(error.max <= 1e-5, `maximum absolute score error ${error.max}`);
    return error.max;
}
