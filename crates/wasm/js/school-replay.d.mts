import type { RecognitionResult } from './recognizer.mjs';

type Candidate = RecognitionResult['candidates'][number];
type Span = Candidate['spans'][number];
type InkRange = Span['ink'][number];
type XY = [number, number];
type RegionSpan = Span & { regions: { polygon: XY[] }[] };
type ImageSource = {
    id: string; revision: string; width: number; height: number; orientation: 0 | 90 | 180 | 270;
};
export type RecognitionResultV2 = Omit<RecognitionResult, 'version' | 'candidates'> & {
    version: 2;
    image: ImageSource | null;
    candidates: (Omit<Candidate, 'spans'> & { spans: RegionSpan[] })[];
};

export type ReplayRequest = (
    { text: string; spans?: Span[] } |
    { result: RecognitionResult | RecognitionResultV2; candidate: number }
) & {
    hand: string;
    seed?: string;
    inkml?: string;
    placement?: { fit?: 'none' | 'ink' | 'regions'; scale?: number; slantDelta?: number; origin?: XY };
};

interface Letter {
    index: number;
    character: string;
}
interface GestureReport {
    version: 2;
    text: string;
    hand: string;
    seed: string;
    scale: number | null;
    slantDelta: number | null;
    characters: (Letter & {
        status: string;
        source: InkRange[];
        model: InkRange[];
        heightRatio: number | null;
        slantDelta: number | null;
        shapeDistance: number | null;
        matches: { sourceStroke: number; modelStroke: number; reversed: boolean; distance: number }[];
        findings: { kind: string; severity: 'minor' | 'major'; stroke: number | null }[];
    })[];
}

export interface SchoolReplay {
    label: 'School example';
    text: string;
    hand: string;
    seed: string;
    candidate: number | null;
    image: ImageSource | null;
    spans: RegionSpan[];
    report: GestureReport | null;
    inkml: string;
    /** Repeated x, y, pressure, timeMs, penDown, letter. Zero penDown starts a trace. */
    points: Float64Array;
    characters: (Letter & {
        sourceSpans: number[];
        strokes: {
            number: number;
            model: InkRange;
            start: XY;
            arrowTo: XY | null;
            markTiming: 'letter' | 'lift' | 'word' | null;
        }[];
    })[];
}

export function createSchoolReplay(wasm: BufferSource | WebAssembly.Module): Promise<{
    replay(request: ReplayRequest): Promise<SchoolReplay>;
}>;
