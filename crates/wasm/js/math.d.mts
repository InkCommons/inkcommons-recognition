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
    /** Rescore with the loaded LaTeX prior (default true when one is loaded). */
    prior?: boolean;
    signal?: AbortSignal;
}

export interface MathPageOptions extends MathOptions {
    ruling?: Ruling;
}

export interface MathSystemOptions extends MathOptions {
    /** Read a braced system of equations as a system (ADR 0050). */
    systems: true;
}

/** Maths system result v1 (docs/spec/math-system.md): a left brace and two to
 * six equations. Each row is a maths result with one candidate, whose stroke
 * indices are local to the row's `strokes`. */
export interface MathSystemResult {
    kind: 'math-system';
    version: 1;
    vocabulary: string;
    partial: false;
    model: { id: string; version: string };
    /** Input stroke index of the brace. */
    brace: number;
    rows: { strokes: number[]; result: MathRecognitionResult }[];
    /** `\\begin{cases} … \\\\ … \\end{cases}` */
    latex: string;
    mathml: string;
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
    /** Optional LaTeX prior file (`inkcommons-latex-prior 1`, M8.11c). */
    prior?: Uint8Array;
    /** Its weight, above 0 and at most 16; required with `prior` (M8.11c: 0.25). */
    priorWeight?: number;
}

export interface MathRecognizer {
    /** Read all strokes, in writing order, as one maths region. */
    recognize(strokes: RecognitionInk, options: MathSystemOptions): Promise<MathRecognitionResult | MathSystemResult>;
    recognize(strokes: RecognitionInk, options?: MathOptions): Promise<MathRecognitionResult>;
    recognizeFlat(ink: FlatInk, options: MathSystemOptions): Promise<MathRecognitionResult | MathSystemResult>;
    recognizeFlat(ink: FlatInk, options?: MathOptions): Promise<MathRecognitionResult>;
    /** Analyse a page (M5.2) and read each maths region found. */
    recognizePage(strokes: RecognitionInk, options?: MathPageOptions): Promise<MathPage>;
    recognizePageFlat(ink: FlatInk, options?: MathPageOptions): Promise<MathPage>;
    /** The loaded LaTeX prior's weight, or null without a prior. */
    readonly priorWeight: number | null;
    /** Wasm linear memory capacity in bytes. */
    readonly memoryBytes: number;
}

export function createMathRecognizer(
    wasm: BufferSource | WebAssembly.Module,
    files: MathModelFiles,
): Promise<MathRecognizer>;
