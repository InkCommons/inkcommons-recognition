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
 * `inline-math` read characters without the lexicon or LM; `inline-math` and
 * `alphanumeric` use the maths LM if one is loaded (ADR 0032).
 */
export type OutputType = 'auto' | 'text' | 'number' | 'alphanumeric' | 'inline-math';

export const OUTPUT_TYPES: readonly OutputType[];

/**
 * A result v1 object. `outputType` records the type used. It is not
 * enumerable, so `JSON.stringify` still writes a valid result v1.
 */
export type RecognitionReading = RecognitionResult & { readonly outputType: OutputType };

type InkRange = { stroke: number; start: number; end: number };

/** Score terms in natural log units (ADR 0029). */
export interface DebugScoreParts {
    /** Weighted character LM log probabilities, except numeric-class scalars. */
    lm: number;
    /** Weighted constant score of digits and operators (ADR 0026 §3). */
    numeric: number;
    wordBonus: number;
    charBonus: number;
    /** Unknown word penalties of a lexicon, zero or negative. */
    lexicon: number;
    words: number;
    chars: number;
    numericChars: number;
}

/**
 * What the recogniser saw and decided for one request (ADR 0029). A
 * diagnostic format, not a shared contract: check `version`. Stroke and
 * point indices refer to the original ink. See docs/spec/recognition-debug.md.
 */
export interface RecognitionDebug {
    version: 1;
    model: {
        id: string;
        version: string;
        /** Encoder columns, including the blank. */
        classes: number;
        blank: number;
        /** Scalar of each column, null for the blank. */
        alphabet: (string | null)[];
    };
    request: {
        language: string;
        decoder: 'greedy' | 'beam';
        outputType: OutputType;
        /** Columns the output type allows (the class mask), increasing. */
        allowed: number[];
        markOrder: 'off' | 'strokes' | 'split';
        maxCandidates: number;
        beamWidth: number;
        lexicon: boolean;
        lm: boolean;
        /** null without an LM or when every available order is used. */
        lmOrder: number | null;
        lmWeight: number;
        wordBonus: number;
        charBonus: number;
        numericLogProb: number;
        unknownWordPenalty: number | null;
    };
    marks: {
        mode: 'off' | 'strokes' | 'split';
        /** Per original stroke: host stroke of a delayed mark, or null. */
        hosts: (number | null)[];
        /** Strokes detected as delayed marks. */
        moved: number[];
        reordered: boolean;
        /** Recognition order as pieces of original strokes. */
        order: InkRange[];
    };
    preprocess: {
        /** Resampling step in normalised line heights. */
        step: number;
        /**
         * Input to normalised coordinates: subtract `origin`, then
         * y -= baseline·x, x -= slant·y, then x' = (x − left) / scale and
         * y' = (y − top) / scale.
         */
        transform: {
            origin: [number, number];
            baseline: number;
            slant: number;
            left: number;
            top: number;
            scale: number;
        } | null;
        /** Normalised resampled points, one per frame (y down). */
        x: number[];
        y: number[];
        /** Indices of points that start a stroke or piece. */
        starts: number[];
        /** Original [stroke, point] of each resampled point. */
        source: [number, number][];
        /** Display estimates in normalised units. Not model inputs. */
        estimate: {
            /** Baseline y = baseline[0] + baseline[1] · x. */
            baseline: [number, number];
            xHeight: number;
            /** Lean from the vertical, positive to the right. */
            slantDegrees: number;
        } | null;
    };
    frames: {
        count: number;
        topK: number;
        /** Blank probability per frame. */
        blank: number[];
        /** Frame-major best non-blank columns (count × topK), before the mask. */
        classes: number[];
        probs: number[];
        /** Original [stroke, start, end) points behind each frame. */
        samples: [number, number, number][];
    };
    /** The best candidate's path. null without a candidate. */
    alignment: {
        text: string;
        chars: {
            char: string;
            /** Half-open non-blank run of the best path. */
            frames: { start: number; end: number };
            /** Points sampled by those frames, as in result v1 spans. */
            ink: InkRange[];
            /** Dense extent: blank gaps split, delayed marks attached. */
            extent: InkRange[];
        }[];
    } | null;
    /** Same order as the result candidates. total = optical + sum of language terms. */
    candidates: {
        text: string;
        score: number;
        total: number;
        /** CTC log likelihood under the class mask. */
        optical: number;
        language: DebugScoreParts;
    }[];
    /** Milliseconds per WebAssembly call, measured by the wrapper. */
    timings: {
        request: number;
        marks: number;
        preprocess: number;
        encode: number;
        decode: number;
        report: number;
        serialize: number;
        total: number;
    };
}

export interface SessionOptions {
    languages?: readonly string[];
    maxCandidates?: number;
    greedy?: boolean;
    /** Integer 2–256. Defaults to 4 with an LM, 16 otherwise (also with the maths LM). */
    beamWidth?: number;
    /** Maximum suffix length in Unicode scalars, 1–6. Requires an LM. Default 4, or 5 with the maths LM. */
    lmOrder?: number;
    /** Nonnegative multiplier for LM log probabilities. Requires an LM. Default 0.35. */
    lmWeight?: number;
    /** Per non-whitespace run. Defaults to 1.5 with an LM, 0 otherwise (also with the maths LM). */
    wordBonus?: number;
    /** Per collapsed scalar including spaces. Defaults to 1 with an LM, 0.5 with the maths LM, 0 otherwise. */
    charBonus?: number;
    /**
     * Delayed accents, dots and bars: `strokes` (default) moves each one after
     * its host stroke before recognition, `off` keeps the writing order and
     * `split` (experimental) also cuts a connected host after the marked letter.
     * Spans always refer to the original strokes.
     */
    markOrder?: 'off' | 'strokes' | 'split';
    /**
     * Defaults to `auto`. Types other than `auto` and `text` ignore the lexicon and LM.
     * `inline-math` and `alphanumeric` use the maths LM if one is loaded; `number` never does.
     */
    outputType?: OutputType;
    /**
     * Test-time augmentation of the final reading (ADR 0053), off by default:
     * pool 3 readings (the ink and two shears) or 5 (also two stretches).
     * Takes about 3 or 5 times as long as a plain reading. Session previews
     * never use it, and `debug` rejects it.
     */
    tta?: 'off' | { variants: 1 | 3 | 5 };
}

export interface Options extends SessionOptions {
    signal?: AbortSignal;
    /**
     * Also return a {@link RecognitionDebug} as the non-enumerable `debug`
     * property of the result (ADR 0029). Base reader batch methods only:
     * writer adapters reject it.
     */
    debug?: boolean;
    onPartial?: (snapshot: RecognitionResult) => void;
}

export interface RecognitionSession {
    addStroke(stroke: FlatStroke): Promise<void>;
    undo(): Promise<boolean>;
    preview(): Promise<RecognitionReading & { partial: true }>;
    finish(): Promise<RecognitionReading & { partial: false }>;
    dispose(): void;
}

/** A result with `debug: true`. `JSON.stringify` still writes a result v1. */
export type DebugReading = RecognitionReading & { readonly debug: RecognitionDebug };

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

/** One text line of a multi-line reading. */
export interface LineReading {
    /** Page stroke indices, in capture order. */
    strokes: number[];
    /** `[minX, minY, maxX, maxY]` of the line's ink. */
    box: [number, number, number, number];
    /** Slope of the line's track, dy/dx with y down. */
    slope: number;
    result: RecognitionReading;
}

/** Lines top to bottom; `text` joins their best readings with "\n". */
export interface MultilineReading {
    version: 1;
    lines: LineReading[];
    text: string;
}

/** Optional ruled-paper hint for page analysis, in ink units. */
export interface Ruling {
    origin: [number, number];
    slope: number;
    spacing: number;
}

/** One host correction of the page partition, with host stroke IDs (#324). */
export type PageOverride =
    | { op: 'toLine'; stroke: number; anchor: number }
    | { op: 'toWord'; stroke: number; anchor: number }
    | { op: 'merge'; a: number; b: number }
    | { op: 'split'; strokes: number[] }
    | { op: 'class'; stroke: number; class: 'text' | 'drawing' };

/** Page stroke indices, in capture order within each group. */
export interface PageLayout {
    /** Top to bottom; words left to right. */
    lines: { strokes: number[]; words: number[][] }[];
    drawings: number[][];
    math: number[][];
    /** Every empty stroke and ambiguous mark. */
    unresolved: number[];
    /** A spatial search hit a cell or neighbour limit. */
    overflow: boolean;
}

export interface PageAnalysisOptions {
    ruling?: Ruling;
    /** One unique host ID per stroke; required with `overrides`. */
    ids?: number[];
    overrides?: PageOverride[];
    signal?: AbortSignal;
}

export interface PageEditOptions extends PageAnalysisOptions {
    /** Newer than the last `update`; `update` of the same revision may follow its `preview`. */
    revision: number;
    ids: number[];
}

/** One reading per layout line, in the same order. Preview readings of changed lines are partial. */
export interface PageReading {
    layout: PageLayout;
    results: RecognitionResult[];
}

/**
 * The page under edit. Each call carries the whole page. Lines whose IDs and
 * samples are unchanged keep their last final reading.
 */
export interface PageEditor {
    /** Fresh grouping, cached finals and a greedy partial reading of every other line. */
    preview(ink: RecognitionInk, options: PageEditOptions): Promise<PageReading>;
    /** Final readings (batch defaults) of the changed lines. */
    update(ink: RecognitionInk, options: PageEditOptions): Promise<PageReading>;
}

export interface Recognizer extends BatchReader {
    /** Split the ink into text lines (Rust `lines::segment_lines`) and read each one. `debug` is not supported. */
    recognizeMultiline(ink: RecognitionInk, options?: Omit<Options, 'debug' | 'onPartial'>): Promise<MultilineReading>;
    recognize(ink: RecognitionInk, options: Options & { debug: true }): Promise<DebugReading>;
    recognize(ink: RecognitionInk, options?: Options): Promise<RecognitionReading>;
    recognizeFlat(ink: FlatInk, options: Options & { debug: true }): Promise<DebugReading>;
    recognizeFlat(ink: FlatInk, options?: Options): Promise<RecognitionReading>;
    recognizeInkML(xml: string, options: Options & { debug: true }): Promise<DebugReading>;
    recognizeInkML(xml: string, options?: Options): Promise<RecognitionReading>;
    rebuildAdapter(samples: readonly WriterSample[], options?: RebuildOptions): Promise<RebuildReport>;
    /** `debug` is rejected: sessions have no debug runs. */
    createSession(options?: SessionOptions): Promise<RecognitionSession>;
    createAdapter(options?: { seed?: number }): Promise<WriterAdapter>;
    /** Group a page into text lines, words, drawings and formula regions (ADR 0013). */
    analyzePage?(ink: RecognitionInk, options?: PageAnalysisOptions): Promise<PageLayout>;
    /**
     * Start editing a page, replacing any open page of this instance. Only
     * without a lexicon or language models; rejects otherwise.
     */
    openPage?(options?: { languages?: string[]; maxCandidates?: number }): Promise<PageEditor>;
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
    /**
     * Optional maths character LM (`lm/math-5.lm`) for `inline-math` and
     * `alphanumeric` (ADR 0032). Absent: those types read without an LM.
     */
    mathLm?: Uint8Array;
}): Promise<Recognizer>;
