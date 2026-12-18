export type RecognitionInk = readonly (readonly {
    readonly x: number;
    readonly y: number;
    readonly t?: number;
    readonly pressure?: number;
}[])[];

type Samples = readonly number[] | Float32Array | Float64Array
    | Uint8Array | Uint8ClampedArray | Uint16Array | Uint32Array
    | Int8Array | Int16Array | Int32Array;

export interface FlatStroke {
    x: Samples;
    y: Samples;
    t?: Samples | readonly (number | null)[];
    pressure?: Samples | readonly (number | null)[];
}

export interface FlatInk extends FlatStroke {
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

/**
 * Classes the decoder may emit (ADR 0026). `auto` reads everything and, with
 * an LM, scores digits and operators as one class. `text` keeps letters and
 * word punctuation with the lexicon and LM. `number`, `alphanumeric` and
 * `inline-math` read characters without the lexicon or LM.
 */
export type OutputType = 'auto' | 'text' | 'number' | 'alphanumeric' | 'inline-math';

export const OUTPUT_TYPES: readonly OutputType[];

/**
 * A result v1 object. `outputType` records the type used. It is not
 * enumerable, so `JSON.stringify` still writes a valid result v1.
 */
export type RecognitionReading = RecognitionResult & { readonly outputType: OutputType };

export interface SessionOptions {
    languages?: readonly string[];
    maxCandidates?: number;
    greedy?: boolean;
    /** Integer 2–256. Defaults to 4 with an LM, 16 otherwise. */
    beamWidth?: number;
    /** Maximum suffix length in Unicode scalars, 1–6. Requires an LM. Default 4. */
    lmOrder?: number;
    /** Nonnegative multiplier for LM log probabilities. Requires an LM. Default 0.35. */
    lmWeight?: number;
    /** Per non-whitespace run. Defaults to 1.5 with an LM, 0 otherwise. */
    wordBonus?: number;
    /** Per collapsed scalar including spaces. Defaults to 1 with an LM, 0 otherwise. */
    charBonus?: number;
    /**
     * Delayed accents, dots and bars: `strokes` (default) moves each one after
     * its host stroke before recognition, `off` keeps the writing order and
     * `split` (experimental) also cuts a connected host after the marked letter.
     * Spans always refer to the original strokes.
     */
    markOrder?: 'off' | 'strokes' | 'split';
    /** Defaults to `auto`. Types other than `auto` and `text` ignore the lexicon and LM. */
    outputType?: OutputType;
}

export interface Options extends SessionOptions {
    signal?: AbortSignal;
    onPartial?: (snapshot: RecognitionResult) => void;
}

export interface RecognitionSession {
    addStroke(stroke: FlatStroke): Promise<void>;
    undo(): Promise<boolean>;
    preview(): Promise<RecognitionReading & { partial: true }>;
    finish(): Promise<RecognitionReading & { partial: false }>;
    dispose(): void;
}

export interface BatchReader {
    recognize(ink: RecognitionInk, options?: Options): Promise<RecognitionReading>;
    recognizeFlat(ink: FlatInk, options?: Options): Promise<RecognitionReading>;
    recognizeInkML(xml: string, options?: Options): Promise<RecognitionReading>;
}

export const MAX_ADAPTER_BYTES: number;

export interface WriterAdapter extends BatchReader {
    readonly baseHash: string;
    addConfirmed(ink: RecognitionInk | FlatInk | string, text: string): Promise<void>;
    update(): Promise<{ step: number; index: number; frames: number; loss: number }>;
    undo(): Promise<boolean>;
    reset(): Promise<void>;
    exportBytes(): Promise<Uint8Array>;
    importBytes(bytes: Uint8Array): Promise<void>;
    dispose(): void;
}

export interface WriterSample {
    ink: RecognitionInk | FlatInk | string;
    text: string;
    excluded?: boolean;
}

export interface RebuildOptions {
    seed?: number;
    epochs?: number;
    learningRate?: number;
    holdout?: number;
    returnAdapter?: boolean;
    signal?: AbortSignal;
    onProgress?: (step: { completed: number; total: number; index: number; evaluating: boolean }) => void;
}

export interface WriterScore {
    exactMatches: number;
    exactMatchRate: number;
    edits: number;
    characters: number;
    cer: number;
}

export interface RebuildReport {
    training: number;
    updates: number;
    holdout: number[];
    base: WriterScore | null;
    rebuilt: WriterScore | null;
    adapter?: Uint8Array;
}

export interface Recognizer extends BatchReader {
    rebuildAdapter(samples: readonly WriterSample[], options?: RebuildOptions): Promise<RebuildReport>;
    createSession(options?: SessionOptions): Promise<RecognitionSession>;
    createAdapter(options?: { seed?: number }): Promise<WriterAdapter>;
    readonly memoryBytes: number;
}

export function debouncePreview(callback: () => void, delay?: number, maxWait?: number): {
    schedule(): void;
    cancel(): void;
};

export function createRecognizer(wasm: BufferSource | WebAssembly.Module, files: {
    weights: Uint8Array;
    alphabet: Uint8Array;
    lexicon?: Uint8Array;
    lm?: Uint8Array;
}): Promise<Recognizer>;
