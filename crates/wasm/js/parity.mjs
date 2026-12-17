import assert from 'node:assert/strict';

// Native and wasm32 math libraries can round activations differently.
export function compare(actual, expected) {
    let maxError = 0;
    assert.equal(actual.candidates.length, expected.candidates.length);
    const candidates = actual.candidates.map((candidate, i) => {
        const score = expected.candidates[i].score;
        maxError = Math.max(maxError, Math.abs(score - candidate.score));
        return { ...candidate, score };
    });
    assert.deepEqual({ ...actual, candidates }, expected);
    assert.ok(maxError <= 1e-5, `maximum absolute score error ${maxError}`);
    return maxError;
}
