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
    samples: readonly (CaptureSample | { text: string; prompt?: string; strokes: readonly PadStroke[] })[];
}): Blob;

/** One capture-profile InkML document for pad strokes. Escape `truth` for XML first. */
export function inkmlDocument(strokes: readonly PadStroke[], truth?: string, language?: Language): string;
