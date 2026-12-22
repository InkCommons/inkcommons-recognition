type PointerType = 'pen' | 'mouse' | 'touch' | 'unknown';
type Language = 'fr' | 'en' | 'und';
type PageLanguage = 'fr' | 'en';

interface PadStroke {
    pointerType: PointerType;
    points: readonly { x: number; y: number; t: number; pressure: number }[];
}

export interface CaptureSample {
    ink: string;
    text: string;
    prompt: string;
    pointerTypes: PointerType[];
    language: Language;
    excluded?: boolean;
    /**
     * The language of the page the prompt was shown on, which sets the decimal
     * separator shown (fr: comma, en: point). `text` keeps what was written.
     * Absent in older ZIPs.
     */
    lang?: PageLanguage;
    /**
     * When it was written, ISO 8601 UTC with milliseconds and `Z`: the first
     * pen-down and the last pen-up. Both or neither; the InkML context
     * timestamp equals `startedAt`. Absent in older ZIPs.
     */
    startedAt?: string;
    endedAt?: string;
    /** Lowest and highest pressure of the ink. Derived from the ink, also for older ZIPs. */
    pressure?: { min: number; max: number };
    /** The pad's guides when the sample was written, in ink coordinates. Absent in older ZIPs. */
    guides?: CaptureGuides;
    /** The drawn prompt, with `CaptureCollection.draw`: all three or none. */
    promptId?: string;
    category?: PromptCategory;
    /** The reading type the page used for this prompt. */
    outputType?: CaptureReading['outputType'];
    /** The evaluate page's reading of this sample, if any. */
    reading?: CaptureReading;
    /** The reading with the writer's adapter, when the run was adapted. Needs `reading`. */
    adaptedReading?: CaptureAdaptedReading;
}

/**
 * Writing guides of the pad, in the ink's coordinates (CSS px): x-height from
 * the baseline to the dashed midline, the pad's line height and the baseline's Y.
 */
export interface CaptureGuides {
    xHeight: number;
    lineHeight: number;
    baselineY: number;
    unit: 'CSS px';
    /** The paper shown behind the pad. Absent in older ZIPs. */
    paper?: CapturePaper;
    /**
     * Spacing of the drawn ruling in CSS px (1e-3 to 1e4): the lowercase height
     * for baseline and lines, one square for grid, one main 8 mm interline for
     * Seyès. Only with a `paper` other than `none`.
     */
    paperSize?: number;
    /** Seyès margin in main squares from the left edge, integer 0 to 3. Only with `paper: 'seyes'`. */
    margin?: 0 | 1 | 2 | 3;
    /**
     * The catalogue ruling drawn behind the pad: an id of the InkCommons Core
     * rulings catalogue (`rulingIds`). Only with a `paper` other than `none`,
     * which then names the closest of the five papers.
     */
    ruling?: string;
}

/** Ruling ids accepted as `guides.ruling` (schema/ruling-ids.json). */
export const rulingIds: readonly string[];

/** The site's Paper control: none, baseline, writing lines (baseline and x-height line), grid, Seyès ruling. */
export type CapturePaper = 'none' | 'baseline' | 'lines' | 'grid' | 'seyes';

/** Categories of the text prompt pools (data/prompts/text-v2 in InkCommons Recognition). */
export type PromptCategory = 'letters' | 'words' | 'sentences' | 'numbers' | 'symbols';
export const promptCategories: readonly PromptCategory[];

/** A run drawn at random from a prompt pool, reproducible from the seed. */
export interface CaptureDraw {
    pool: string;
    version: number;
    /** SHA-256 of the pool's category files. */
    sha256: string;
    category: PromptCategory | 'mixed';
    /** 32-bit unsigned seed. */
    seed: number;
    /** Number of prompts drawn; samples may be fewer (skipped prompts). */
    count: number;
    /** Distinct prompt ids, in drawing order. */
    ids: string[];
}

/** How the writer wrote (M1.5). `detail`, a short free text without personal or brand information, goes with `other` only. */
export type InputMethod = 'finger' | 'stylus-screen' | 'pen-tablet' | 'mouse' | 'trackpad' | 'other';
export const inputMethods: readonly InputMethod[];
/** Page languages a sample may record in `lang`. */
export const pageLanguages: readonly PageLanguage[];
export type CaptureInput =
    | { method: Exclude<InputMethod, 'other'>; guessed: InputMethod }
    | { method: 'other'; detail: string; guessed: InputMethod };

/** A model reading recorded by the evaluate page, to compare runs across model versions. */
export interface CaptureReading {
    text: string;
    /** Edit distance to the reference, in code points after NFC. */
    errors: number;
    /** errors divided by the reference length. */
    cer: number;
    /** Hub repository and commit, or "local" for a local bundle. */
    model: { id: string; revision: string };
    outputType: 'auto' | 'text' | 'number' | 'alphanumeric' | 'inline-math';
    /** Decoding settings as passed to the recogniser, plus the language model file. */
    decoding: Record<string, number | boolean | string | string[] | null>;
}

/** Summary of an evaluate run. `count` is the number of samples, each with a reading. */
/**
 * A reading by the same model and reading type once adapted to the writer.
 * `adapter` is the SHA-256 of the personal adapter file (.icwa), never the
 * file; `split` says whether the sample trained it or was held out.
 */
export interface CaptureAdaptedReading extends CaptureReading {
    adapter: string;
    split: 'train' | 'heldout';
}
export const adaptationSplits: readonly ('train' | 'heldout')[];

export interface CaptureRun {
    at: string;
    set: string;
    count: number;
    skipped: number;
    exact: number;
    cer: number;
    threshold: { exact: number; cer: number };
    low: boolean;
    /** Exact readings and CER per category, when every sample names its category. */
    categories?: Partial<Record<PromptCategory, { count: number; exact: number; cer: number }>>;
}

/**
 * Uses allowed by the writer. Both false is a personal export, not a
 * contribution. Training requires evaluation.
 */
export type ContributorUses =
    | { evaluation: false; training: false }
    | { evaluation: true; training: boolean };

/**
 * How the writer is credited (ADR 0025). `anonymous` stores no name. `named`
 * carries a name or pseudonym in NFC: 1–64 characters, single spaces between
 * words, no control or format characters. It is never checked as a real name.
 */
export type CaptureContributor =
    | { version: 1; credit: 'anonymous'; uses: ContributorUses }
    | { version: 1; credit: 'named'; name: string; uses: ContributorUses };

export interface CaptureCollection {
    list: 'fr' | 'en' | 'custom';
    language: Language;
    device: 'unspecified' | 'phone' | 'tablet' | 'computer';
    /** A v1 ZIP has none and reads as a personal export: anonymous, no uses. */
    contributor: CaptureContributor;
    /** `{ method: 'unknown' }` for ZIPs written before the input method. */
    input: CaptureInput | { method: 'unknown' };
    run: CaptureRun | null;
    /** null for captures not drawn from a prompt pool. */
    draw: CaptureDraw | null;
    /** The writer licensed the ink under CC BY 4.0. False when the manifest has no licence. */
    licenceAccepted: boolean;
    /** CC BY 4.0 accepted and evaluation allowed. A ZIP without a licence is not publishable. */
    publishable: boolean;
    samples: CaptureSample[];
}

/** The licence a writer can grant on their own contribution. */
export const licence: { id: 'CC-BY-4.0'; url: 'https://creativecommons.org/licenses/by/4.0/legalcode.en' };

/** Publishable only with CC BY 4.0 accepted and evaluation allowed. */
/** An ISO 8601 UTC time with milliseconds and `Z` that reads back unchanged. */
export function isUtcTime(value: unknown): boolean;

export function publishable(contributor: { uses?: { evaluation?: boolean } } | undefined, accepted: boolean): boolean;

export function readCaptureZip(file: Blob | Uint8Array): Promise<CaptureCollection>;

/** Omitting `contributor` writes a personal export: anonymous, no uses. Names are normalised to NFC. */
export function writeCaptureZip(collection: {
    list: CaptureCollection['list'];
    device?: CaptureCollection['device'];
    language?: Language;
    contributor?:
        | { version?: 1; credit: 'anonymous'; uses: ContributorUses }
        | { version?: 1; credit: 'named'; name: string; uses: ContributorUses };
    /** Writes `licence` (CC BY 4.0, accepted) when true. Default false: no licence, not publishable. */
    licenceAccepted?: boolean;
    /** Omitted, null or `{ method: 'unknown' }` writes no input. */
    input?: CaptureInput | { method: 'unknown' } | null;
    /** Needed by samples that carry a prompt id. */
    draw?: CaptureDraw | null;
    /** Needs a reading on every sample. */
    run?: CaptureRun | null;
    samples: readonly (CaptureSample | { text: string; prompt?: string; strokes: readonly PadStroke[]; guides?: CaptureGuides;
        reading?: CaptureReading; adaptedReading?: CaptureAdaptedReading; lang?: PageLanguage;
        startedAt?: string | null; endedAt?: string | null })[];
}): Blob;

/** One capture-profile InkML document for pad strokes. Escape `truth` for XML first. */
export function inkmlDocument(strokes: readonly PadStroke[], truth?: string, language?: Language): string;
