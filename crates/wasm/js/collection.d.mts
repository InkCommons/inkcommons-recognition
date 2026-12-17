type PointerType = 'pen' | 'mouse' | 'touch' | 'unknown';
type Language = 'fr' | 'en' | 'und';

export interface CaptureSample {
    ink: string;
    text: string;
    prompt: string;
    pointerTypes: PointerType[];
    language: Language;
    excluded?: boolean;
}

export interface CaptureCollection {
    list: 'fr' | 'en' | 'custom';
    language: Language;
    device: 'unspecified' | 'phone' | 'tablet' | 'computer';
    samples: CaptureSample[];
}

export function readCaptureZip(file: Blob | Uint8Array): Promise<CaptureCollection>;

export function writeCaptureZip(collection: {
    list: CaptureCollection['list'];
    device?: CaptureCollection['device'];
    language?: Language;
    samples: readonly (CaptureSample | {
        text: string;
        prompt?: string;
        strokes: readonly {
            pointerType: PointerType;
            points: readonly { x: number; y: number; t: number; pressure: number }[];
        }[];
    })[];
}): Blob;
