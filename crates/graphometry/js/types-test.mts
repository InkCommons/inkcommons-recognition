// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

// Compile-only fixture: it must not be executed.
import { createGraphometry, type GraphometryReport, type Measurement, type MetricId, type MeasurementUnit } from './graphometry.mjs';

const api = await createGraphometry(new ArrayBuffer(0));
void createGraphometry(new Uint8Array(0));
void createGraphometry({} as WebAssembly.Module);
const result: GraphometryReport = api.measure({ inkml: '<ink/>', documentId: 'example' });
const timed = api.measure({ inkml: '<ink/>', documentId: 'example', timeUnit: 'milliseconds' });
const unit: 'milliseconds' | 'seconds' | null = timed.source.time_unit;
const turning: MetricId = 'stroke.signed_turning_angle';
const radians: MeasurementUnit = 'rad';
void [turning, radians];
void unit;
for (const stroke of result.strokes) {
    for (const measurement of stroke.measurements) {
        const metric: Measurement = measurement;
        if (metric.status === 'unavailable') {
            const missing: null = metric.value;
            const reason: string = metric.reason;
            void [missing, reason];
            // @ts-expect-error unavailable measurements do not contain a numeric value
            const incorrect: number = metric.value;
            void incorrect;
        } else {
            const value: number = metric.value;
            const noReason: null = metric.reason;
            void [value, noReason];
        }
    }
}
// @ts-expect-error invalid time units must be rejected
api.measure({ inkml: '<ink/>', documentId: 'example', timeUnit: 'minutes' });
// @ts-expect-error the identifier is required
api.measure({ inkml: '<ink/>' });
// @ts-expect-error measurement is synchronous and does not return a promise
const promise: Promise<GraphometryReport> = api.measure({ inkml: '<ink/>', documentId: 'example' });
void promise;

// @ts-expect-error null is not an accepted explicit time unit
api.measure({ inkml: '<ink/>', documentId: 'example', timeUnit: null });
// @ts-expect-error the Wasm argument is bytes or a compiled module, not a URL
createGraphometry('graphometry.wasm');
