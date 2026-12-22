// ADR 0019. Deliberately limited to the capture page's store-only ZIP32 dialect.
const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const maxBytes = 64 * 1024 * 1024;
const units = { X: 'CSS px', Y: 'CSS px', T: 'ms from first point of sample', F: 'PointerEvent.pressure' };

function check(valid, field) {
    if (!valid) throw new Error('invalid capture ' + field);
}

function crc32(bytes) {
    let crc = 0xffffffff;
    for (const byte of bytes) {
        crc ^= byte;
        for (let i = 0; i < 8; i++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
    }
    return ~crc >>> 0;
}

function headers(name, data, offset) {
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 10, true);
    local.setUint16(12, 0x21, true); // Fixed 1980-01-01. No capture date.
    local.setUint32(14, crc32(data), true);
    local.setUint32(18, data.length, true);
    local.setUint32(22, data.length, true);
    local.setUint16(26, name.length, true);
    const central = new DataView(new ArrayBuffer(46));
    central.setUint32(0, 0x02014b50, true);
    central.setUint16(4, 10, true);
    new Uint8Array(central.buffer, 6).set(new Uint8Array(local.buffer, 4));
    central.setUint32(42, offset, true);
    return [new Uint8Array(local.buffer), new Uint8Array(central.buffer)];
}

function endRecord(count, offset, size) {
    const end = new DataView(new ArrayBuffer(22));
    end.setUint32(0, 0x06054b50, true);
    end.setUint16(8, count, true);
    end.setUint16(10, count, true);
    end.setUint32(12, size, true);
    end.setUint32(16, offset, true);
    return new Uint8Array(end.buffer);
}

function zip(files) {
    const entries = [], directory = [];
    let offset = 0, size = 0;
    for (const [filename, text] of files) {
        const name = encoder.encode(filename), data = encoder.encode(text);
        const [local, central] = headers(name, data, offset);
        entries.push(local, name, data);
        directory.push(central, name);
        offset += local.length + name.length + data.length;
        size += central.length + name.length;
        check(offset + size + 22 <= maxBytes, 'size');
    }
    return new Blob([...entries, ...directory, endRecord(files.length, offset, size)],
        { type: 'application/zip' });
}

// Check both headers, CRC, offsets and directory against the page's canonical
// encoding. Never follow archive paths, inflate data or trust declared sizes.
function unzip(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const end = bytes.length - 22;
    check(end >= 0, 'ZIP');
    const count = view.getUint16(end + 10, true);
    const start = view.getUint32(end + 16, true);
    const matches = (at, expected) => expected.every((v, i) => bytes[at + i] === v);
    check(count >= 3 && count < 65535 && start < end &&
        matches(end, endRecord(count, start, end - start)), 'directory');
    let offset = 0, central = start;
    const files = new Map();
    for (let i = 0; i < count; i++) {
        check(offset + 30 <= start && central + 46 <= end, 'header');
        const length = view.getUint16(offset + 26, true);
        const at = offset + 30 + length;
        const next = at + view.getUint32(offset + 18, true);
        check(length <= 16 && next <= start && central + 46 + length <= end, 'length');
        const name = bytes.subarray(offset + 30, at);
        const filename = decoder.decode(name);
        check(/^(word-\d{4,5}\.inkml|refs\.tsv|manifest\.json)$/.test(filename) &&
            !files.has(filename), 'filename');
        const data = bytes.subarray(at, next);
        const [entry, record] = headers(name, data, offset);
        check(matches(offset, entry) && matches(central, record) && matches(central + 46, name), 'ZIP entry');
        files.set(filename, decoder.decode(data));
        offset = next;
        central += 46 + length;
    }
    check(offset === start && central === end, 'directory size');
    return files;
}

function label(text) {
    check(typeof text === 'string' && text.trim() && !/[\u0000-\u001f\ud800-\udfff\ufffe\uffff]/u.test(text), 'text');
    return text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
}

function languageFor(list, device) {
    check(['fr', 'en', 'custom'].includes(list) &&
        ['unspecified', 'computer', 'phone', 'tablet'].includes(device), 'metadata');
    return list === 'custom' ? 'und' : list;
}

// ADR 0025. Credit and uses chosen by the writer. No use ticked means a
// personal export, not a contribution. Training requires evaluation. A v1
// manifest has no contributor and reads as a personal, anonymous export.
const defaultContributor = { version: 1, credit: 'anonymous', uses: { evaluation: false, training: false } };
const maxName = 64;
// Words of letters, numbers, punctuation or symbols with their marks,
// separated by single spaces. No control, format or private-use characters.
const namePattern = /^[\p{L}\p{N}\p{P}\p{S}][\p{L}\p{M}\p{N}\p{P}\p{S}]*(?: [\p{L}\p{N}\p{P}\p{S}][\p{L}\p{M}\p{N}\p{P}\p{S}]*)*$/u;

// The writer's own licence for a contribution, as in the maths capture
// (docs/data/math-capture.md). Optional in a v2 manifest: a ZIP without it,
// including every personal and Adapt export, is not publishable.
export const licence = { id: 'CC-BY-4.0', url: 'https://creativecommons.org/licenses/by/4.0/legalcode.en' };

/** Publishable only with CC BY 4.0 accepted and evaluation allowed. */
export function publishable(contributor, accepted) {
    return accepted === true && contributor?.uses?.evaluation === true;
}

function licenceFor(manifest, contributor) {
    if (!('licence' in manifest) && !('publishable' in manifest)) return false;
    const value = manifest.licence;
    const accepted = value === undefined ? false : value.accepted;
    check((value === undefined || (keys(value, ['id', 'url', 'accepted']) && value.id === licence.id &&
        value.url === licence.url && typeof accepted === 'boolean')) &&
        manifest.publishable === publishable(contributor, accepted), 'licence');
    return accepted;
}

// How the writer wrote, chosen and confirmed on the page (M1.5). Pointer
// events can't tell a stylus on a screen from a graphics tablet, so the
// writer says it. `guessed` is the page's suggestion from the pointer types.
// Optional: a ZIP without it reads as method "unknown".
export const inputMethods = ['finger', 'stylus-screen', 'pen-tablet', 'mouse', 'trackpad', 'other'];
const maxText = 64;

// The free text of method "other": same form as a credit name. The page asks
// for no personal or brand information.
function freeText(value, field, normalize) {
    const text = normalize && typeof value === 'string' ? value.trim().replace(/\s+/gu, ' ').normalize('NFC') : value;
    check(typeof text === 'string' && text === text.normalize('NFC') && [...text].length <= maxText &&
        namePattern.test(text), field);
    return text;
}

function inputFor(value, normalize) {
    check(keys(value, ['method', 'detail', 'guessed']) && inputMethods.includes(value.method) &&
        inputMethods.includes(value.guessed) && (value.method === 'other') === ('detail' in value), 'input');
    const input = { method: value.method };
    if (value.method === 'other') input.detail = freeText(value.detail, 'input detail', normalize);
    input.guessed = value.guessed;
    return input;
}

// The evaluate page's reading of each sample and the summary of its run.
// Optional: they let runs be compared across model versions.
const outputTypes = ['auto', 'text', 'number', 'alphanumeric', 'inline-math'];
const finite = (v, min = 0, max = Infinity) => typeof v === 'number' && Number.isFinite(v) && v >= min && v <= max;

function settingsFor(value) {
    check(keys(value, Object.keys(value ?? {})) && Object.keys(value).length <= 16 &&
        Object.entries(value).every(([k, v]) => /^[A-Za-z][A-Za-z0-9]{0,31}$/.test(k) && (v === null ||
            typeof v === 'boolean' || finite(v, -1e9, 1e9) || (typeof v === 'string' && v.length <= 64) ||
            (Array.isArray(v) && v.length <= 8 && v.every(x => typeof x === 'string' && x.length <= 16)))), 'decoding');
    return structuredClone(value);
}

function readingFor(value) {
    check(keys(value, ['text', 'errors', 'cer', 'model', 'outputType', 'decoding']) &&
        typeof value.text === 'string' && [...value.text].length <= 256 &&
        !/[\u0000-\u001f\ud800-\udfff\ufffe\uffff]/u.test(value.text) &&
        Number.isInteger(value.errors) && value.errors >= 0 && finite(value.cer) &&
        keys(value.model, ['id', 'revision']) && typeof value.model.id === 'string' &&
        /^[\w.-]+\/[\w.-]+$/.test(value.model.id) && typeof value.model.revision === 'string' &&
        /^([0-9a-f]{40}|local)$/.test(value.model.revision) && outputTypes.includes(value.outputType), 'reading');
    return { text: value.text, errors: value.errors, cer: value.cer,
        model: { id: value.model.id, revision: value.model.revision }, outputType: value.outputType,
        decoding: settingsFor(value.decoding) };
}

// What the base model read once adapted to the writer (ADR 0018, ADR 0019),
// when the evaluate page adapted it to the run: a reading like `reading`, by
// the same model and reading type, plus `adapter`, the SHA-256 of the
// personal adapter file (.icwa) that read it, and `split`: "train" when the
// sample trained that adapter, "heldout" when it was kept out to measure it.
// The adapter file itself never goes in a ZIP. Optional; every adapted
// reading of a ZIP names the same adapter.
export const adaptationSplits = ['train', 'heldout'];

function adaptedReadingFor(value, reading) {
    check(value !== null && typeof value === 'object' && !Array.isArray(value) && reading !== undefined &&
        typeof value.adapter === 'string' && /^[0-9a-f]{64}$/.test(value.adapter) &&
        adaptationSplits.includes(value.split), 'adapted reading');
    const { adapter, split, ...rest } = value;
    let read;
    try {
        read = readingFor(rest);
    } catch {
        check(false, 'adapted reading');
    }
    check(read.model.id === reading.model.id && read.model.revision === reading.model.revision &&
        read.outputType === reading.outputType, 'adapted reading');
    return { ...read, adapter, split };
}

function adaptedReadings(samples, readings) {
    const adapted = samples.map((s, i) => (s.adaptedReading === undefined || s.adaptedReading === null ? undefined :
        adaptedReadingFor(s.adaptedReading, readings[i])));
    check(new Set(adapted.filter(Boolean).map(a => a.adapter)).size <= 1, 'adapted reading');
    return adapted;
}

// Prompts drawn at random from the text prompt pools of InkCommons
// Recognition (data/prompts/text-v2, docs/data/text-prompts.md). `draw`
// records the pool, its version and hash, the seed and the drawn prompt ids,
// so a run can be drawn again and compared. Each sample may then name its
// prompt id, category and the reading type used for it. All optional.
export const promptCategories = ['letters', 'words', 'sentences', 'numbers', 'symbols'];
const drawCategories = [...promptCategories, 'mixed'];
const promptId = /^[a-z]\d{3}$/;

function drawFor(value) {
    check(keys(value, ['pool', 'version', 'sha256', 'category', 'seed', 'count', 'ids']) &&
        typeof value.pool === 'string' && /^[a-z][a-z0-9-]{0,63}$/.test(value.pool) &&
        Number.isInteger(value.version) && value.version >= 1 &&
        typeof value.sha256 === 'string' && /^[0-9a-f]{64}$/.test(value.sha256) &&
        drawCategories.includes(value.category) &&
        Number.isInteger(value.seed) && value.seed >= 0 && value.seed <= 0xffffffff &&
        Number.isInteger(value.count) && value.count >= 1 && value.count <= 1000 &&
        Array.isArray(value.ids) && value.ids.length === value.count &&
        value.ids.every(id => typeof id === 'string' && promptId.test(id)) &&
        new Set(value.ids).size === value.count, 'draw');
    const { pool, version, sha256, category, seed, count, ids } = value;
    return { pool, version, sha256, category, seed, count, ids: [...ids] };
}

// The drawn prompt of a sample: its id, category and reading type, all or none.
function drawnFor(sample, draw) {
    const fields = ['promptId', 'category', 'outputType'];
    const present = fields.filter(k => k in sample);
    if (!present.length) return undefined;
    check(present.length === 3 && draw && draw.ids.includes(sample.promptId) &&
        promptCategories.includes(sample.category) &&
        (draw.category === 'mixed' || draw.category === sample.category) &&
        outputTypes.includes(sample.outputType) &&
        (!sample.reading || sample.reading.outputType === sample.outputType), 'drawn prompt');
    return { promptId: sample.promptId, category: sample.category, outputType: sample.outputType };
}

function drawnSamples(samples, draw) {
    const drawn = samples.map(s => drawnFor(s, draw));
    const ids = drawn.filter(Boolean).map(d => d.promptId);
    check(new Set(ids).size === ids.length && samples.length <= (draw?.count ?? Infinity), 'drawn prompts');
    return drawn;
}

// Exact readings and CER per category, when every sample names its category.
function categoriesFor(value, samples) {
    check(keys(value, promptCategories) && samples.every(s => s.drawn), 'run categories');
    const expected = {};
    for (const { drawn } of samples) expected[drawn.category] = (expected[drawn.category] ?? 0) + 1;
    check(Object.keys(value).length === Object.keys(expected).length &&
        Object.entries(value).every(([category, v]) => keys(v, ['count', 'exact', 'cer']) &&
            v.count === expected[category] && Number.isInteger(v.exact) && v.exact >= 0 &&
            v.exact <= v.count && finite(v.cer)), 'run categories');
    return Object.fromEntries(promptCategories.filter(c => c in value).map(c =>
        [c, { count: value[c].count, exact: value[c].exact, cer: value[c].cer }]));
}

function runFor(value, samples) {
    check(keys(value, ['at', 'set', 'count', 'skipped', 'exact', 'cer', 'threshold', 'low', 'categories']) &&
        typeof value.at === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(value.at) &&
        !Number.isNaN(Date.parse(value.at)) && typeof value.set === 'string' && /^[a-z][a-z-]{0,31}$/.test(value.set) &&
        Number.isInteger(value.count) && value.count === samples.length && samples.every(s => s.reading) &&
        Number.isInteger(value.skipped) && value.skipped >= 0 &&
        Number.isInteger(value.exact) && value.exact >= 0 && value.exact <= value.count && finite(value.cer) &&
        keys(value.threshold, ['exact', 'cer']) && finite(value.threshold?.exact, 0, 1) &&
        finite(value.threshold?.cer, 0, 1) && typeof value.low === 'boolean', 'run');
    const run = { at: value.at, set: value.set, count: value.count, skipped: value.skipped, exact: value.exact,
        cer: value.cer, threshold: { exact: value.threshold.exact, cer: value.threshold.cer }, low: value.low };
    if ('categories' in value) run.categories = categoriesFor(value.categories, samples);
    return run;
}

function keys(object, allowed) {
    return object !== null && typeof object === 'object' && !Array.isArray(object) &&
        Object.keys(object).every(k => allowed.includes(k));
}

// A name or pseudonym, never checked against real names. Only its form is checked.
function creditName(name) {
    check(typeof name === 'string' && name === name.normalize('NFC') &&
        [...name].length <= maxName && namePattern.test(name), 'contributor name');
    return name;
}

function contributorFor(value, normalize) {
    if (value === undefined) return structuredClone(defaultContributor);
    check(keys(value, ['version', 'credit', 'name', 'uses']) && keys(value.uses, ['evaluation', 'training']) &&
        (value.version === 1 || (normalize && value.version === undefined)) &&
        typeof value.uses.evaluation === 'boolean' && typeof value.uses.training === 'boolean' &&
        (value.uses.evaluation || !value.uses.training) &&
        (value.credit === 'named') === ('name' in value) &&
        ['anonymous', 'named'].includes(value.credit), 'contributor');
    const contributor = { version: 1, credit: value.credit };
    if (value.credit === 'named') {
        contributor.name = creditName(normalize && typeof value.name === 'string' ?
            value.name.normalize('NFC') : value.name);
    }
    contributor.uses = { evaluation: value.uses.evaluation, training: value.uses.training };
    return contributor;
}

function wordId(i) {
    return 'word-' + String(i + 1).padStart(4, '0');
}

// When a sample was written, in absolute UTC time (recognition/writing-time.mjs on
// the site): `startedAt` at the first pen-down, `endedAt` at the last pen-up
// (the last point of the last stroke), ISO 8601 with milliseconds and `Z` as
// `toISOString` writes them. Both or neither; files keep UTC.
const isoTime = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/;

export function isUtcTime(value) {
    return typeof value === 'string' && isoTime.test(value) && new Date(value).toISOString() === value;
}

// A sample given to the writer may leave them undefined or null; a manifest
// read back (`read`) must leave both keys out.
function timesOf(sample, read = false) {
    const { startedAt, endedAt } = sample;
    const absent = read ? !('startedAt' in sample) && !('endedAt' in sample) :
        (startedAt === undefined || startedAt === null) && (endedAt === undefined || endedAt === null);
    if (absent) return {};
    check(isUtcTime(startedAt) && isUtcTime(endedAt) && startedAt <= endedAt, 'sample time');
    return { startedAt, endedAt };
}

// The InkML context timestamp the T channel counts from: `startedAt`.
function timestampXml(startedAt) {
    return startedAt ? `\n    <timestamp xml:id="start" timeString="${startedAt}"/>` : '';
}

function timestampOf(ink) {
    return /<timestamp xml:id="start" timeString="([^"]*)"\/>/.exec(ink)?.[1];
}

function documentXml(traces, truth, language, startedAt) {
    const traceIds = traces.map((_, i) => 't' + i);
    const profile = { version: 1, traceIds, truthSpans: [], recognition: null };
    return `<?xml version="1.0" encoding="UTF-8"?>
<ink xmlns="http://www.w3.org/2003/InkML">
  <context>
    <traceFormat>
      <channel name="X" type="decimal"/>
      <channel name="Y" type="decimal"/>
      <channel name="T" type="decimal" units="ms"/>
      <channel name="F" type="decimal"/>
    </traceFormat>${timestampXml(startedAt)}
  </context>
  <annotation type="truth">${truth}</annotation>
  <annotation type="source">inkcommons-capture</annotation>
  <annotation type="language">${language}</annotation>
  <annotation type="inkcommons-profile" encoding="application/json">${JSON.stringify(profile)}</annotation>
${traces.map((data, i) => `  <trace xml:id="t${i}">${data}</trace>`).join('\n')}
</ink>
`;
}

// Match only the exact profile emitted by capture/export.js, including empty
// truth spans. Preserve every trace verbatim when changing the truth.
function validateXml(ink, language, pointerTypes) {
    const truth = /<annotation type="truth">([^<]*)<\/annotation>/.exec(ink)?.[1];
    const traces = Array.from(ink.matchAll(/<trace xml:id="t\d+">([^<]*)<\/trace>/g), m => m[1]);
    const startedAt = timestampOf(ink);
    check(startedAt === undefined || isUtcTime(startedAt), 'InkML timestamp');
    check(traces.length && traces.length === pointerTypes.length && truth !== undefined &&
        documentXml(traces, truth, language, startedAt) === ink, 'InkML profile');
    for (const trace of traces) {
        for (const point of trace.split(', ')) {
            const values = point.split(' ');
            check(values.length === 4 && values.every(v => Number.isFinite(+v) && String(+v) === v), 'point');
        }
    }
    return truth;
}

// The pad's writing guides when the sample was written, in the ink's own
// coordinates (CSS px, as X and Y): x-height (baseline to dashed midline),
// line height (the pad's line box) and the baseline's Y. The writer can change
// the guide size; the ink is never rescaled, so this lets normalisation and
// analysis compare ink with the guides it was written on. Optional: older
// ZIPs have none and readers must not need it.
// The paper shown behind the pad is optional too: `paper` (none, baseline,
// writing lines, grid or Seyès ruling), `paperSize` (the spacing of the drawn
// ruling in CSS px, only with a paper other than none) and `margin` (the
// Seyès margin in main squares from the left edge, only with Seyès). Kept
// when present, never added when absent.
// `ruling` (optional) names the catalogue ruling drawn behind the pad, an id
// of the InkCommons Core rulings catalogue (schema/ruling-ids.json, copied
// here); `paper` then gives the closest of the five papers, never none.
export const rulingIds = Object.freeze([
    'ar-naskh-dots',
    'ar-ruqah-dots',
    'ar-school-four-line',
    'cal-copperplate-4',
    'cal-copperplate-5',
    'cal-copperplate-7',
    'cal-foundational-3',
    'cal-foundational-3.8',
    'cal-gothic-2',
    'cal-gothic-3.8',
    'cal-italic-2',
    'cal-italic-3',
    'cal-italic-3.8',
    'cal-ornamental-slanted-3',
    'cal-ornamental-slanted-4',
    'cn-fangge-10',
    'cn-huigongge',
    'cn-jiugongge',
    'cn-mizige',
    'cn-pinyin-4',
    'cn-pinyin-tianzige',
    'cn-tianzige-14',
    'de-lineatur-1',
    'de-lineatur-2',
    'de-lineatur-27',
    'de-lineatur-28',
    'de-lineatur-3',
    'de-lineatur-4',
    'es-cuadricula-4',
    'es-pauta-2.5',
    'es-pauta-3.5',
    'es-pauta-4-lines-5',
    'es-squares-guides-3',
    'es-squares-guides-4',
    'fr-graphisme-10',
    'fr-graphisme-20',
    'fr-graphisme-30',
    'fr-ligne-8',
    'fr-petits-carreaux-5',
    'fr-seyes-2',
    'fr-seyes-2.5',
    'fr-seyes-3',
    'gb-handwriting-15',
    'gb-narrow-feint',
    'gb-wide-feint',
    'hist-cahier-ecriture-fr',
    'hist-copybook-roundhand',
    'hist-copybook-us-slanted',
    'in-devanagari-four-line',
    'in-four-line',
    'in-single-line',
    'in-two-line',
    'int-dys-highlighted',
    'int-sky-grass-earth',
    'it-quadretti-10',
    'it-quadretti-5',
    'it-rigatura-a',
    'it-rigatura-b',
    'it-rigatura-c',
    'jp-genkoyoshi-20x20',
    'jp-renshucho-10',
    'jp-renshucho-15',
    'kr-kkakdugi-10',
    'kr-wongoji-20x20',
    'ru-kletka-5',
    'ru-kosaya-lineyka',
    'ru-uzkaya-lineyka',
    'us-college-ruled',
    'us-narrow-ruled',
    'us-primary-1-2',
    'us-primary-5-8',
    'us-wide-ruled',
]);
const knownRulings = new Set(rulingIds);
function guidesFor(value) {
    const papers = ['none', 'baseline', 'lines', 'grid', 'seyes'];
    const paper = value?.paper;
    const ruled = paper !== undefined && paper !== 'none';
    check(keys(value, ['xHeight', 'lineHeight', 'baselineY', 'unit', 'paper', 'paperSize', 'margin', 'ruling']) &&
        value.unit === 'CSS px' &&
        finite(value.xHeight, 1e-3, 1e4) && finite(value.lineHeight, 1e-3, 1e4) &&
        value.xHeight <= value.lineHeight && finite(value.baselineY, -1e6, 1e6) &&
        (paper === undefined || papers.includes(paper)) &&
        (value.paperSize === undefined || (ruled && finite(value.paperSize, 1e-3, 1e4))) &&
        (value.margin === undefined || (paper === 'seyes' && Number.isInteger(value.margin) &&
            value.margin >= 0 && value.margin <= 3)) &&
        (value.ruling === undefined || (ruled && knownRulings.has(value.ruling))), 'guides');
    return { xHeight: value.xHeight, lineHeight: value.lineHeight, baselineY: value.baselineY, unit: 'CSS px',
        ...(paper === undefined ? {} : { paper }),
        ...(value.paperSize === undefined ? {} : { paperSize: value.paperSize }),
        ...(value.margin === undefined ? {} : { margin: value.margin }),
        ...(value.ruling === undefined ? {} : { ruling: value.ruling }) };
}

// Lowest and highest pressure (F channel) of a sample while writing. Points
// with pressure 0 are lift points (a PointerEvent reports 0 when no button is
// pressed, as at pen up) and are left out; if every point is 0 the range is
// 0 to 0. Equal values mean the device reported none or a constant, as when a
// pen reaches the browser as a mouse. Derived from the ink, so a manifest
// can't contradict it. Same rule as Ink::pressure_range in Rust.
// withLifts gives the earlier definition, every point included, to accept
// ZIPs written before lift points were left out.
function pressureOf(ink, withLifts = false) {
    let min = Infinity, max = -Infinity;
    for (const [, trace] of ink.matchAll(/<trace xml:id="t\d+">([^<]*)<\/trace>/g)) {
        for (const point of trace.split(', ')) {
            const f = Number(point.split(' ')[3]);
            if (f === 0 && !withLifts) continue;
            if (f < min) min = f;
            if (f > max) max = f;
        }
    }
    return min === Infinity ? { min: 0, max: 0 } : { min, max };
}

function metadata(prompt, pointerTypes) {
    label(prompt);
    check(Array.isArray(pointerTypes) && pointerTypes.every(t =>
        ['pen', 'touch', 'mouse', 'unknown'].includes(t)), 'pointer types');
}

function padXml(strokes, truth, language, startedAt) {
    check(Array.isArray(strokes) && strokes.length, 'strokes');
    const start = strokes[0].points[0]?.t;
    return documentXml(strokes.map(({ points }) => {
        check(Array.isArray(points) && points.length, 'trace');
        return points.map(({ x, y, t, pressure }) => {
            check([x, y, t, pressure].every(Number.isFinite), 'point');
            return `${x} ${y} ${t - start} ${pressure}`;
        }).join(', ');
    }), truth, language, startedAt);
}

/** One InkML document for the current pad, in the capture profile, for download. */
export function inkmlDocument(strokes, truth = '', language = 'und') {
    return padXml(strokes, truth, language);
}

// The language of the page a prompt was shown on (docs/data/contribution-protocol.md):
// it sets the decimal separator shown, a comma in French and a point in
// English. The text keeps what the writer wrote; nothing is converted.
// Optional: older ZIPs have none.
export const pageLanguages = ['fr', 'en'];

function langFor(value) {
    check(pageLanguages.includes(value), 'lang');
    return value;
}

/** Read a private capture ZIP. The returned samples can go directly to rebuildAdapter. */
export async function readCaptureZip(file) {
    check(file instanceof Blob || file instanceof Uint8Array, 'input');
    check((file.size ?? file.byteLength) <= maxBytes, 'size');
    const files = unzip(file instanceof Blob ? new Uint8Array(await file.arrayBuffer()) : file);
    const manifest = JSON.parse(files.get('manifest.json'));
    const { version, list, language, device, samples } = manifest;
    check(keys(manifest, ['version', 'list', 'language', 'device', 'input', 'draw', 'units', 'samples',
        'contributor', 'licence', 'publishable', 'run']) &&
        (version === 1 ? ['contributor', 'licence', 'publishable', 'input', 'draw', 'run'].every(k => !(k in manifest)) :
            version === 2 && 'contributor' in manifest) &&
        language === languageFor(list, device) &&
        Object.keys(units).every(k => manifest.units?.[k] === units[k]) &&
        Array.isArray(samples) && samples.length === files.size - 2, 'manifest');
    const refs = files.get('refs.tsv')?.split('\n');
    check(refs?.length === samples.length + 1 && refs.at(-1) === '', 'references');
    const contributor = contributorFor(manifest.contributor, false);
    const licenceAccepted = licenceFor(manifest, contributor);
    const input = 'input' in manifest ? inputFor(manifest.input, false) : { method: 'unknown' };
    check(samples.every(s => keys(s, ['id', 'file', 'prompt', 'corrected', 'pointerTypes', 'pressure', 'guides',
        'promptId', 'category', 'outputType', 'reading', 'adaptedReading', 'lang', 'startedAt', 'endedAt'])), 'sample fields');
    const draw = 'draw' in manifest ? drawFor(manifest.draw) : null;
    const readings = samples.map(s => ('reading' in s ? readingFor(s.reading) : undefined));
    const adapted = adaptedReadings(samples, readings);
    const drawn = drawnSamples(samples.map((s, i) => ({ ...s, reading: readings[i] })), draw);
    const run = 'run' in manifest ? runFor(manifest.run, readings.map((reading, i) => ({ reading, drawn: drawn[i] }))) : null;
    return { list, language, device, input, draw, contributor, licenceAccepted,
        publishable: publishable(contributor, licenceAccepted), run,
        samples: samples.map(({ id, file, prompt, corrected, pointerTypes, pressure, guides, lang, ...rest }, i) => {
        metadata(prompt, pointerTypes);
        check(id === wordId(i) && file === id + '.inkml' && files.has(file) &&
            refs[i].startsWith(id + '\t'), 'sample');
        const text = refs[i].slice(id.length + 1);
        const ink = files.get(file);
        // When it was written; the InkML records the same start.
        const times = timesOf(rest, true);
        check(timestampOf(ink) === times.startedAt, 'sample time');
        check(corrected === (text !== prompt) && validateXml(ink, language, pointerTypes) === label(text), 'truth');
        // The range is recomputed without lift points. A stored range must match
        // it, or the earlier definition that kept them (ZIPs from before that rule).
        const range = pressureOf(ink);
        const same = r => pressure.min === r.min && pressure.max === r.max;
        check(pressure === undefined || (keys(pressure, ['min', 'max']) &&
            (same(range) || same(pressureOf(ink, true)))), 'pressure');
        return { ink, text, prompt, pointerTypes, pressure: range, ...(guides === undefined ? {} : { guides: guidesFor(guides) }),
            language, ...(lang === undefined ? {} : { lang: langFor(lang) }), ...times, ...drawn[i], ...(readings[i] ? { reading: readings[i] } : {}),
            ...(adapted[i] ? { adaptedReading: adapted[i] } : {}) };
    }) };
}

/**
 * Write selected samples as a v2 capture. Only capture fields leave the local
 * collection. Without a contributor, write a personal export: anonymous, no uses.
 * `licenceAccepted` records the writer's CC BY 4.0 licence. Without it the
 * manifest has no licence and is not publishable.
 */
export function writeCaptureZip({ list, device = 'unspecified', input, draw, contributor,
    licenceAccepted = false, run, samples }) {
    const language = languageFor(list, device);
    check(Array.isArray(samples) && samples.length && samples.length <= 65532, 'sample count');
    check(typeof licenceAccepted === 'boolean', 'licence');
    const who = contributorFor(contributor, true);
    const manifest = { version: 2, list, language, device };
    // An "unknown" method, as read from an old ZIP, is written as no input.
    if (input !== undefined && input !== null && input.method !== 'unknown') manifest.input = inputFor(input, true);
    const drawn = draw === undefined || draw === null ? null : drawFor(draw);
    if (drawn) manifest.draw = drawn;
    Object.assign(manifest, { units, contributor: who });
    if (licenceAccepted) manifest.licence = { ...licence, accepted: true };
    manifest.publishable = publishable(who, licenceAccepted);
    const readings = samples.map(s => (s.reading === undefined || s.reading === null ? undefined : readingFor(s.reading)));
    const adapted = adaptedReadings(samples, readings);
    const prompts = drawnSamples(samples.map((s, i) => {
        const fields = Object.fromEntries(['promptId', 'category', 'outputType']
            .filter(k => s[k] !== undefined && s[k] !== null).map(k => [k, s[k]]));
        return { ...fields, reading: readings[i] };
    }), drawn);
    if (run !== undefined && run !== null) {
        manifest.run = runFor(run, readings.map((reading, i) => ({ reading, drawn: prompts[i] })));
    }
    manifest.samples = [];
    const files = [], refs = [];
    for (const [i, sample] of samples.entries()) {
        const { text, prompt = text, strokes } = sample;
        const truth = label(text);
        check(!sample.excluded && (sample.language === undefined || sample.language === language), 'selection');
        const times = timesOf(sample);
        let { ink, pointerTypes } = sample;
        check((ink === undefined) !== (strokes === undefined), 'ink source');
        if (ink === undefined) {
            ink = padXml(strokes, truth, language, times.startedAt);
            pointerTypes = strokes.map(s => s.pointerType);
        }
        metadata(prompt, pointerTypes);
        validateXml(ink, language, pointerTypes);
        check(timestampOf(ink) === times.startedAt, 'sample time');
        const id = wordId(i), file = id + '.inkml';
        files.push([file, ink.replace(/<annotation type="truth">[^<]*/, () => '<annotation type="truth">' + truth)]);
        refs.push(id + '\t' + text + '\n');
        const entry = { id, file, prompt, corrected: text !== prompt, pointerTypes, pressure: pressureOf(ink) };
        if (sample.guides !== undefined && sample.guides !== null) entry.guides = guidesFor(sample.guides);
        if (sample.lang !== undefined && sample.lang !== null) entry.lang = langFor(sample.lang);
        // When it was written, UTC (first pen-down, last pen-up).
        Object.assign(entry, times);
        Object.assign(entry, prompts[i]);
        if (readings[i]) entry.reading = readings[i];
        if (adapted[i]) entry.adaptedReading = adapted[i];
        manifest.samples.push(entry);
    }
    files.push(['refs.tsv', refs.join('')], ['manifest.json', JSON.stringify(manifest, null, 2) + '\n']);
    return zip(files);
}
