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

export interface SessionOptions {
    languages?: readonly string[];
    maxCandidates?: number;
    greedy?: boolean;
}

export interface Options extends SessionOptions {
    signal?: AbortSignal;
    onPartial?: (snapshot: RecognitionResult) => void;
}

export interface RecognitionSession {
    addStroke(stroke: FlatStroke): Promise<void>;
    undo(): Promise<boolean>;
    preview(): Promise<RecognitionResult & { partial: true }>;
    finish(): Promise<RecognitionResult & { partial: false }>;
    dispose(): void;
}

export interface BatchReader {
    recognize(ink: RecognitionInk, options?: Options): Promise<RecognitionResult>;
    recognizeFlat(ink: FlatInk, options?: Options): Promise<RecognitionResult>;
    recognizeInkML(xml: string, options?: Options): Promise<RecognitionResult>;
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

export interface Recognizer extends BatchReader {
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
