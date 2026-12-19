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

function documentXml(traces, truth, language) {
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
    </traceFormat>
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
    check(traces.length && traces.length === pointerTypes.length && truth !== undefined &&
        documentXml(traces, truth, language) === ink, 'InkML profile');
    for (const trace of traces) {
        for (const point of trace.split(', ')) {
            const values = point.split(' ');
            check(values.length === 4 && values.every(v => Number.isFinite(+v) && String(+v) === v), 'point');
        }
    }
    return truth;
}

function metadata(prompt, pointerTypes) {
    label(prompt);
    check(Array.isArray(pointerTypes) && pointerTypes.every(t =>
        ['pen', 'touch', 'mouse', 'unknown'].includes(t)), 'pointer types');
}

function padXml(strokes, truth, language) {
    check(Array.isArray(strokes) && strokes.length, 'strokes');
    const start = strokes[0].points[0]?.t;
    return documentXml(strokes.map(({ points }) => {
        check(Array.isArray(points) && points.length, 'trace');
        return points.map(({ x, y, t, pressure }) => {
            check([x, y, t, pressure].every(Number.isFinite), 'point');
            return `${x} ${y} ${t - start} ${pressure}`;
        }).join(', ');
    }), truth, language);
}

/** One InkML document for the current pad, in the capture profile, for download. */
export function inkmlDocument(strokes, truth = '', language = 'und') {
    return padXml(strokes, truth, language);
}

/** Read a private capture ZIP. The returned samples can go directly to rebuildAdapter. */
export async function readCaptureZip(file) {
    check(file instanceof Blob || file instanceof Uint8Array, 'input');
    check((file.size ?? file.byteLength) <= maxBytes, 'size');
    const files = unzip(file instanceof Blob ? new Uint8Array(await file.arrayBuffer()) : file);
    const manifest = JSON.parse(files.get('manifest.json'));
    const { version, list, language, device, samples } = manifest;
    check(keys(manifest, ['version', 'list', 'language', 'device', 'units', 'samples', 'contributor',
        'licence', 'publishable']) &&
        (version === 1 ? !('contributor' in manifest) && !('licence' in manifest) && !('publishable' in manifest) :
            version === 2 && 'contributor' in manifest) &&
        language === languageFor(list, device) &&
        Object.keys(units).every(k => manifest.units?.[k] === units[k]) &&
        Array.isArray(samples) && samples.length === files.size - 2, 'manifest');
    const refs = files.get('refs.tsv')?.split('\n');
    check(refs?.length === samples.length + 1 && refs.at(-1) === '', 'references');
    const contributor = contributorFor(manifest.contributor, false);
    const licenceAccepted = licenceFor(manifest, contributor);
    return { list, language, device, contributor, licenceAccepted,
        publishable: publishable(contributor, licenceAccepted), samples: samples.map(({ id, file, prompt, corrected, pointerTypes }, i) => {
        metadata(prompt, pointerTypes);
        check(id === wordId(i) && file === id + '.inkml' && files.has(file) &&
            refs[i].startsWith(id + '\t'), 'sample');
        const text = refs[i].slice(id.length + 1);
        const ink = files.get(file);
        check(corrected === (text !== prompt) && validateXml(ink, language, pointerTypes) === label(text), 'truth');
        return { ink, text, prompt, pointerTypes, language };
    }) };
}

/**
 * Write selected samples as a v2 capture. Only capture fields leave the local
 * collection. Without a contributor, write a personal export: anonymous, no uses.
 * `licenceAccepted` records the writer's CC BY 4.0 licence. Without it the
 * manifest has no licence and is not publishable.
 */
export function writeCaptureZip({ list, device = 'unspecified', contributor, licenceAccepted = false, samples }) {
    const language = languageFor(list, device);
    check(Array.isArray(samples) && samples.length && samples.length <= 65532, 'sample count');
    check(typeof licenceAccepted === 'boolean', 'licence');
    const who = contributorFor(contributor, true);
    const manifest = { version: 2, list, language, device, units, contributor: who };
    if (licenceAccepted) manifest.licence = { ...licence, accepted: true };
    manifest.publishable = publishable(who, licenceAccepted);
    manifest.samples = [];
    const files = [], refs = [];
    for (const [i, sample] of samples.entries()) {
        const { text, prompt = text, strokes } = sample;
        const truth = label(text);
        check(!sample.excluded && (sample.language === undefined || sample.language === language), 'selection');
        let { ink, pointerTypes } = sample;
        check((ink === undefined) !== (strokes === undefined), 'ink source');
        if (ink === undefined) {
            ink = padXml(strokes, truth, language);
            pointerTypes = strokes.map(s => s.pointerType);
        }
        metadata(prompt, pointerTypes);
        validateXml(ink, language, pointerTypes);
        const id = wordId(i), file = id + '.inkml';
        files.push([file, ink.replace(/<annotation type="truth">[^<]*/, () => '<annotation type="truth">' + truth)]);
        refs.push(id + '\t' + text + '\n');
        manifest.samples.push({ id, file, prompt, corrected: text !== prompt, pointerTypes });
    }
    files.push(['refs.tsv', refs.join('')], ['manifest.json', JSON.stringify(manifest, null, 2) + '\n']);
    return zip(files);
}
