// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

/** An explicitly attested unit for each trace's own time channel. */
export type TimeUnit = 'milliseconds' | 'seconds';

/**
 * `source_unit` and `source_unit/s` are uncalibrated placeholders, not UCUM
 * codes. `s` is elapsed seconds, `rad` is radians and `1` is dimensionless.
 */
export type MeasurementUnit = 'source_unit' | 'source_unit/s' | 's' | 'rad' | '1';

/** Metric identifiers produced by this experimental version of the engine. */
export type MetricId =
    | 'stroke.bounding_box_width'
    | 'stroke.bounding_box_height'
    | 'stroke.arc_length'
    | 'stroke.straightness'
    | 'stroke.signed_turning_angle'
    | 'stroke.unsigned_turning_angle'
    | 'stroke.duration'
    | 'stroke.mean_velocity'
    | 'stroke.mean_pressure';

interface MeasurementBase {
    metric_id: MetricId;
    definition_version: '0.1.0';
    level: 'stroke';
    /** Numerical uncertainty is not estimated by this version. */
    uncertainty: null;
    method: string;
}

/** Narrow on `status` before using `value`, `unit` or `reason`. */
export type Measurement = MeasurementBase & (
    | { status: 'measured' | 'estimated'; value: number; unit: MeasurementUnit; reason: null }
    | { status: 'unavailable'; value: null; unit: null; reason: string }
);

export interface StrokeReport {
    /** Zero-based source trace ordinal. */
    ordinal: number;
    /** Original InkML xml:id when present. */
    trace_id: string | null;
    point_count: number;
    measurements: Measurement[];
}

/** Experimental report; the source InkML remains authoritative. */
export interface GraphometryReport {
    schema_version: '0.1.0';
    software_version: string;
    preprocessing: 'none';
    source: {
        document_id: string;
        coordinate_system: 'unverified_source_units';
        /** The adapter does not infer whether ink is human, synthetic or recovered. */
        origin: 'unknown';
        /** Null unless the caller explicitly supplied a time unit. */
        time_unit: TimeUnit | null;
    };
    strokes: StrokeReport[];
}

export interface GraphometryRequest {
    inkml: string;
    documentId: string;
    /**
     * Supplying this asserts that each trace uses the given unit and a
     * consistent local clock. The parser cannot verify those assumptions or
     * relationships between clocks. Omit when not verified.
     */
    timeUnit?: TimeUnit;
}

export interface Graphometry {
    /**
     * Measure synchronously in memory. Throws on invalid/unsupported InkML,
     * unsupported time units or requests exceeding the adapter's limits.
     */
    measure(request: GraphometryRequest): GraphometryReport;
}

/**
 * Instantiate supplied Wasm bytes locally; no network or storage is used.
 * TypeScript treats WebAssembly.Module structurally; the object intersection
 * rules out primitive values, while runtime validation remains necessary.
 */
export function createGraphometry(wasm: BufferSource | (WebAssembly.Module & object)): Promise<Graphometry>;
