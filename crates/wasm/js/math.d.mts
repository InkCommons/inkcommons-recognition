import type { FlatInk, RecognitionInk } from './recognizer.mjs';

type InkRange = { stroke: number; start: number; end: number };

export type MathRelation = 'Right' | 'Sup' | 'Sub' | 'Above' | 'Below' | 'Inside';

/** Maths result v1 (docs/spec/math-result.md). Stroke indices are region-local. */
export interface MathRecognitionResult {
    kind: 'math';
    version: 1;
    vocabulary: string;
    partial: boolean;
    model: { id: string; version: string };
    candidates: {
        score: number;
        symbols: {
            label: string;
            score: number;
            ink: InkRange[];
            alternatives: { label: string; score: number }[];
        }[];
        relations: { parent: number; child: number; relation: MathRelation }[];
        latex: string;
        mathml: string;
        unassigned: InkRange[];
    }[];
}

/** Main baselines in ink units, y increasing downwards. */
export interface Ruling {
    origin: readonly [number, number];
    /** dy/dx of the paper lines. */
    slope: number;
    spacing: number;
}

export interface MathOptions {
    /** Integer 1–16, default 5. */
    maxCandidates?: number;
    signal?: AbortSignal;
}

export interface MathPageOptions extends MathOptions {
    ruling?: Ruling;
}

/** A maths InkML annotation region: page stroke ordinals and a reading. */
export interface MathRegion {
    strokes: number[];
    truth: null;
    result: MathRecognitionResult;
}

export interface MathPage {
    layout: {
        lines: { strokes: number[]; words: number[][] }[];
        drawings: number[][];
        math: number[][];
        unresolved: number[];
        overflow: boolean;
    };
    /** One per `layout.math` region, in that order. */
    math: MathRegion[];
}

export interface MathModelFiles {
    pairs: Uint8Array;
    pairsAlphabet: Uint8Array;
    context: Uint8Array;
    contextAlphabet: Uint8Array;
    /** Written to every result. Defaults to inkcommons-math-stroke-model, local. */
    model?: { id: string; version: string };
}

export interface MathRecognizer {
    /** Read all strokes, in writing order, as one maths region. */
    recognize(strokes: RecognitionInk, options?: MathOptions): Promise<MathRecognitionResult>;
    recognizeFlat(ink: FlatInk, options?: MathOptions): Promise<MathRecognitionResult>;
    /** Analyse a page (M5.2) and read each maths region found. */
    recognizePage(strokes: RecognitionInk, options?: MathPageOptions): Promise<MathPage>;
    recognizePageFlat(ink: FlatInk, options?: MathPageOptions): Promise<MathPage>;
    /** Wasm linear memory capacity in bytes. */
    readonly memoryBytes: number;
}

export function createMathRecognizer(
    wasm: BufferSource | WebAssembly.Module,
    files: MathModelFiles,
): Promise<MathRecognizer>;
