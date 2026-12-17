export type RecognitionInk = readonly (readonly {
    readonly x: number;
    readonly y: number;
    readonly t?: number;
    readonly pressure?: number;
}[])[];

type Samples = readonly number[] | Float32Array | Float64Array
    | Uint8Array | Uint8ClampedArray | Uint16Array | Uint32Array
    | Int8Array | Int16Array | Int32Array;

export interface FlatInk {
    x: Samples;
    y: Samples;
    t?: Samples | readonly (number | null)[];
    pressure?: Samples | readonly (number | null)[];
    offsets: Samples;
}

export interface RecognitionResult {
    version: 1;
    partial: boolean;
    language: string;
    model: { id: string; version: string };
    candidates: {
        text: string;
        score: number;
        spans: {
            kind: 'word' | 'character';
            chars: { start: number; end: number };
            ink: { stroke: number; start: number; end: number }[];
        }[];
    }[];
}

export interface Options {
    languages?: readonly string[];
    maxCandidates?: number;
    signal?: AbortSignal;
    onPartial?: (snapshot: RecognitionResult) => void;
    greedy?: boolean;
}

export interface Recognizer {
    recognize(ink: RecognitionInk, options?: Options): Promise<RecognitionResult>;
    recognizeFlat(ink: FlatInk, options?: Options): Promise<RecognitionResult>;
    recognizeInkML(xml: string, options?: Options): Promise<RecognitionResult>;
    readonly memoryBytes: number;
}

export function createRecognizer(wasm: BufferSource | WebAssembly.Module, files: {
    weights: Uint8Array;
    alphabet: Uint8Array;
    lexicon?: Uint8Array;
    lm?: Uint8Array;
}): Promise<Recognizer>;
