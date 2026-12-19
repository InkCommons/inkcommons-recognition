type PointerType = 'pen' | 'mouse' | 'touch' | 'unknown';
type Language = 'fr' | 'en' | 'und';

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
    /** The evaluate page's reading of this sample, if any. */
    reading?: CaptureReading;
}

/** How the writer wrote (M1.5). `detail`, a short free text without personal or brand information, goes with `other` only. */
export type InputMethod = 'finger' | 'stylus-screen' | 'pen-tablet' | 'mouse' | 'trackpad' | 'other';
export const inputMethods: readonly InputMethod[];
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
export interface CaptureRun {
    at: string;
    set: string;
    count: number;
    skipped: number;
    exact: number;
    cer: number;
    threshold: { exact: number; cer: number };
    low: boolean;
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
    /** The writer licensed the ink under CC BY 4.0. False when the manifest has no licence. */
    licenceAccepted: boolean;
    /** CC BY 4.0 accepted and evaluation allowed. A ZIP without a licence is not publishable. */
    publishable: boolean;
    samples: CaptureSample[];
}

/** The licence a writer can grant on their own contribution. */
export const licence: { id: 'CC-BY-4.0'; url: 'https://creativecommons.org/licenses/by/4.0/legalcode.en' };

/** Publishable only with CC BY 4.0 accepted and evaluation allowed. */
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
    /** Needs a reading on every sample. */
    run?: CaptureRun | null;
    samples: readonly (CaptureSample | { text: string; prompt?: string; strokes: readonly PadStroke[] })[];
}): Blob;

/** One capture-profile InkML document for pad strokes. Escape `truth` for XML first. */
export function inkmlDocument(strokes: readonly PadStroke[], truth?: string, language?: Language): string;
