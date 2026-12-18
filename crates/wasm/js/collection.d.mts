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
}

/** Uses allowed by the writer. Evaluation is required to contribute. Training is opt-in. */
export interface ContributorUses {
    evaluation: true;
    training: boolean;
}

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
    /** A v1 ZIP has none and reads as anonymous, evaluation only. */
    contributor: CaptureContributor;
    samples: CaptureSample[];
}

export function readCaptureZip(file: Blob | Uint8Array): Promise<CaptureCollection>;

/** Omitting `contributor` writes the defaults: anonymous, evaluation only. Names are normalised to NFC. */
export function writeCaptureZip(collection: {
    list: CaptureCollection['list'];
    device?: CaptureCollection['device'];
    language?: Language;
    contributor?:
        | { version?: 1; credit: 'anonymous'; uses: ContributorUses }
        | { version?: 1; credit: 'named'; name: string; uses: ContributorUses };
    samples: readonly (CaptureSample | { text: string; prompt?: string; strokes: readonly PadStroke[] })[];
}): Blob;

/** One capture-profile InkML document for pad strokes. Escape `truth` for XML first. */
export function inkmlDocument(strokes: readonly PadStroke[], truth?: string, language?: Language): string;
