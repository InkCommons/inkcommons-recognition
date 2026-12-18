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

export type MarkTiming = 'letter' | 'lift' | 'word';
/** Omitted fields take the hand preset's defaults. Unknown keys are rejected. */
export interface GestureSettings {
    marks?: { accents?: MarkTiming; dots?: MarkTiming; tBars?: MarkTiming };
    writer?: {
        handedness?: 'right' | 'left';
        position?: 'below' | 'beside' | 'above';
        /** `auto`: left to right for both hands, either direction accepted in the report. */
        crossbar?: 'auto' | 'left-to-right' | 'right-to-left';
        /** Clockwise degrees, -90 to 90. Changes pressure only. */
        paperRotation?: number;
        /** Clockwise degrees, -180 to 180. Changes pressure only. */
        penAngle?: number;
    };
}
/** Every field resolved, as recorded in the replay and the report. */
export type ResolvedSettings = {
    marks: Required<NonNullable<GestureSettings['marks']>>;
    writer: Required<NonNullable<GestureSettings['writer']>>;
};

export type ReplayRequest = (
    { text: string; spans?: Span[] } |
    { result: RecognitionResult | RecognitionResultV2; candidate: number }
) & {
    hand: string;
    seed?: string;
    inkml?: string;
    placement?: { fit?: 'none' | 'ink' | 'regions'; scale?: number; slantDelta?: number; origin?: XY };
} & GestureSettings;

interface Letter {
    index: number;
    character: string;
}
interface GestureReport {
    version: 3;
    text: string;
    hand: string;
    seed: string;
    settings: ResolvedSettings;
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
    settings: ResolvedSettings;
    /** Schematic nib-to-grip direction, clockwise degrees from +x on the page. */
    gripAngle: number;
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
