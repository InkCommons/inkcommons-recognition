// Style statistics of the private page (ADR 0043): every section of a v1
// style profile, drawn as plain HTML tables and inline SVG in currentColor.
// Loaded after app.js and uses its helpers (t, el, cell, svgEl, $). No
// dependency, no outbound request. Colours live only in app.css.
'use strict';

Object.assign(strings.en, {
  secFrame: 'Frame and input', secMeasures: 'Summary measures', secLetters: 'Letters and allographs',
  secMarks: 'Marks', secJoins: 'Joins', secLayout: 'Layout', secKinematics: 'Kinematics',
  secPressure: 'Pressure and tilt', secMath: 'Maths',
  colMeasure: 'Measure', colEstimate: 'Estimate (mean)', colCi: 'CI95 of the mean', colSd: 'sd',
  colDist: 'Distribution', colCoverage: 'Coverage', colStatus: 'Status',
  colBetween: 'Between writers (mean ± sd)', colWithin: 'Within writer (pooled sd)', colPooled: 'Pooled mean',
  colWriterValue: 'Writer', colZ: 'z', colPercentile: 'Percentile', colWriters: 'writers',
  colChar: 'Character', colClass: 'Class', colAllographs: 'Allographs', colFallback: 'Fallback',
  colPair: 'Pair', colPconnect: 'p(connect)', colExit: 'Exit height', colEntry: 'Entry height',
  colPosition: 'Position dx, dy', colTiming: 'Timing', colShape: 'Shape',
  onlyN5: 'Only n ≥ 5', bigrams: 'Letter pairs', classPairs: 'Letter class pairs', sortHint: 'Sort',
  distNote: 'Distribution: 5–95 % line, 25–75 % box, median tick and mean dot; mean ± sd when n < 20.',
  envelopeNote: 'Mean strokes on the baseline and x-height; the light envelope spans ±2 sd along each variation mode.',
  betweenEnvelopeNote: 'Dashed: between-writer envelope of the per-writer mean shapes.',
  noEntry: 'none', statusOk: 'ok', 'status-low_n': 'low n', 'status-unavailable': 'unavailable',
  frameScope: 'Scope', frameCreated: 'Month', frameTool: 'Tool', frameParameters: 'Parameters',
  frameFrame: 'Frame', frameInput: 'Input', frameChannels: 'Channels', frameExcluded: 'Left out',
  frameLanguages: 'Languages', frameDevices: 'Devices', frameInputMethods: 'Input methods',
  frameRulings: 'Rulings', framePopulation: 'Writers pooled', frameStrokes: 'strokes', frameCharacters: 'characters',
  'reason-no_text_alignment': 'no text-to-ink alignment', 'reason-no_time_channel': 'no time channel',
  'reason-no_pressure': 'no pressure channel', 'reason-constant_channel': 'constant channel',
  'reason-no_tilt_channel': 'no tilt channel', 'reason-no_formula_ink': 'no formula ink',
  'reason-no_line_segmentation': 'no line segmentation', 'reason-no_multiline_sample': 'no multi-line sample', 'reason-too_few': 'too few observations',
  'reason-too_few_writers': 'too few writers', 'reason-not_applicable': 'not applicable',
  'm-word.slant': 'Slant', 'm-letter.ascender_ratio': 'Ascender ratio', 'm-letter.descender_ratio': 'Descender ratio',
  'm-letter.height_cv': 'Letter height variation', 'm-letter.looped_ascenders': 'Looped ascenders',
  'm-word.letter_width': 'Letter width', 'm-word.gap': 'Word gap', 'm-line.baseline_sd': 'Baseline wobble',
  'm-line.baseline_angle': 'Baseline angle', 'm-stroke.connection_rate': 'Connection rate',
  'm-stroke.lift_before_round': 'Lift before round letters', 'm-stroke.strokes_per_word': 'Strokes per word',
  'm-kinematics.speed': 'Pen-down speed', 'm-kinematics.pause': 'Pen-up pauses', 'm-pressure.level': 'Pressure level',
  population: 'Set of writers', populationOpen: 'Statistics of the selected writers', selectCol: 'Set',
  populationHelp: 'Pooled in memory from the stored profiles of the selected writers: within-writer spread and between-writer spread. Nothing is saved on the server. Export only from 5 writers.',
  populationWriters: 'Writers', populationCompare: 'Compare one writer with the set', populationNone: '(none)',
  populationExport: 'Download the population (private)', populationTooFew: 'Preview only: export needs at least {n} writers.',
  populationPickTwo: 'Select at least two writers with a computed profile.', inSet: 'in the set', notInSet: 'not in the set',
});
Object.assign(strings.fr, {
  secFrame: 'Repère et entrées', secMeasures: 'Mesures de synthèse', secLetters: 'Lettres et allographes',
  secMarks: 'Signes', secJoins: 'Liaisons', secLayout: 'Mise en page', secKinematics: 'Cinématique',
  secPressure: 'Pression et inclinaison', secMath: 'Mathématiques',
  colMeasure: 'Mesure', colEstimate: 'Estimation (moyenne)', colCi: 'IC95 de la moyenne', colSd: 'écart type',
  colDist: 'Distribution', colCoverage: 'Couverture', colStatus: 'État',
  colBetween: 'Entre scripteurs (moyenne ± é.t.)', colWithin: 'Intra-scripteur (é.t. groupé)', colPooled: 'Moyenne groupée',
  colWriterValue: 'Scripteur', colZ: 'z', colPercentile: 'Percentile', colWriters: 'scripteurs',
  colChar: 'Caractère', colClass: 'Classe', colAllographs: 'Allographes', colFallback: 'Repli',
  colPair: 'Paire', colPconnect: 'p(liaison)', colExit: 'Hauteur de sortie', colEntry: 'Hauteur d’entrée',
  colPosition: 'Position dx, dy', colTiming: 'Moment', colShape: 'Forme',
  onlyN5: 'Seulement n ≥ 5', bigrams: 'Paires de lettres', classPairs: 'Paires de classes de lettres', sortHint: 'Trier',
  distNote: 'Distribution : trait 5–95 %, boîte 25–75 %, médiane en tiret et moyenne en point ; moyenne ± é.t. quand n < 20.',
  envelopeNote: 'Tracés moyens sur la ligne de base et la hauteur d’x ; l’enveloppe claire couvre ±2 é.t. le long de chaque mode de variation.',
  betweenEnvelopeNote: 'En tirets : enveloppe entre scripteurs des formes moyennes de chaque scripteur.',
  noEntry: 'aucun', statusOk: 'ok', 'status-low_n': 'n faible', 'status-unavailable': 'indisponible',
  frameScope: 'Portée', frameCreated: 'Mois', frameTool: 'Outil', frameParameters: 'Paramètres',
  frameFrame: 'Repère', frameInput: 'Entrées', frameChannels: 'Canaux', frameExcluded: 'Écartés',
  frameLanguages: 'Langues', frameDevices: 'Appareils', frameInputMethods: 'Modes de saisie',
  frameRulings: 'Réglures', framePopulation: 'Scripteurs groupés', frameStrokes: 'tracés', frameCharacters: 'caractères',
  'reason-no_text_alignment': 'pas d’alignement texte-encre', 'reason-no_time_channel': 'pas de canal temporel',
  'reason-no_pressure': 'pas de canal de pression', 'reason-constant_channel': 'canal constant',
  'reason-no_tilt_channel': 'pas de canal d’inclinaison', 'reason-no_formula_ink': 'pas d’encre de formule',
  'reason-no_line_segmentation': 'pas de segmentation en lignes', 'reason-no_multiline_sample': 'aucun échantillon de plusieurs lignes', 'reason-too_few': 'trop peu d’observations',
  'reason-too_few_writers': 'trop peu de scripteurs', 'reason-not_applicable': 'sans objet',
  'm-word.slant': 'Inclinaison', 'm-letter.ascender_ratio': 'Rapport des hampes', 'm-letter.descender_ratio': 'Rapport des jambages',
  'm-letter.height_cv': 'Variation de hauteur des lettres', 'm-letter.looped_ascenders': 'Hampes bouclées',
  'm-word.letter_width': 'Largeur des lettres', 'm-word.gap': 'Espace entre mots', 'm-line.baseline_sd': 'Ondulation de la ligne de base',
  'm-line.baseline_angle': 'Angle de la ligne de base', 'm-stroke.connection_rate': 'Taux de liaison',
  'm-stroke.lift_before_round': 'Levé avant les rondes', 'm-stroke.strokes_per_word': 'Tracés par mot',
  'm-kinematics.speed': 'Vitesse stylo posé', 'm-kinematics.pause': 'Pauses stylo levé', 'm-pressure.level': 'Niveau de pression',
  population: 'Ensemble de scripteurs', populationOpen: 'Statistiques des scripteurs choisis', selectCol: 'Ensemble',
  populationHelp: 'Regroupé en mémoire à partir des profils enregistrés des scripteurs choisis : dispersion intra-scripteur et dispersion entre scripteurs. Rien n’est enregistré sur le serveur. Export seulement à partir de 5 scripteurs.',
  populationWriters: 'Scripteurs', populationCompare: 'Comparer un scripteur à l’ensemble', populationNone: '(aucun)',
  populationExport: 'Télécharger la population (privé)', populationTooFew: 'Aperçu seulement : l’export demande au moins {n} scripteurs.',
  populationPickTwo: 'Choisissez au moins deux scripteurs dont le profil est calculé.', inSet: 'dans l’ensemble', notInSet: 'hors de l’ensemble',
});

// ---------------------------------------------------------------------------
// Numbers and statuses.

function sfmt(v) {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '–';
  const a = Math.abs(v);
  if (a >= 100) return v.toFixed(0);
  if (a >= 10) return v.toFixed(1);
  return v.toFixed(3);
}

function reasonText(r) {
  return r ? (strings[lang][`reason-${r}`] ?? r) : '';
}

function statusLabel(s) {
  if (!s || !s.status) return '–';
  const base = s.status === 'ok' ? t('statusOk') : t(`status-${s.status}`);
  const parts = [s.reason && reasonText(s.reason), s.fallback && `${t('colFallback')} ${s.fallback.from}`].filter(Boolean);
  return parts.length ? `${base} (${parts.join(' · ')})` : base;
}

function nText(s, writers) {
  if (!s || typeof s.n !== 'number') return '–';
  const w = typeof writers === 'number' ? ` · ${writers} ${t('colWriters')}` : '';
  return `${s.n}${s.n_of ? ` ${s.n_of}` : ''}${w}`;
}

function frequencies(f) {
  return Object.entries(f || {}).map(([k, v]) => `${k} ${sfmt(v)}`).join(', ') || '–';
}

// The central value of a `within` or `between` block, as text.
function centreText(w) {
  if (!w) return '–';
  if (typeof w.mean === 'number') return sfmt(w.mean);
  if (typeof w.mean_direction === 'number') return `${sfmt(w.mean_direction)}° (R ${sfmt(w.resultant_length)})`;
  if (w.frequencies) return frequencies(w.frequencies);
  return '–';
}

function ciText(s) {
  const ci = s?.estimate?.mean_ci95;
  return Array.isArray(ci) ? `${sfmt(ci[0])} – ${sfmt(ci[1])}` : '–';
}

// ---------------------------------------------------------------------------
// Small inline charts.

// One distribution as a strip: 5–95 % line, 25–75 % box, median tick, mean
// dot; mean ± sd when there are no quantiles. `mark` is an extra value (a
// compared writer). Returns null when there is nothing to draw.
function distSvg(w, mark) {
  if (!w || typeof w.mean !== 'number') return null;
  const q = typeof w.q05 === 'number';
  const lo = q ? w.q05 : w.mean - (w.sd || 0);
  const hi = q ? w.q95 : w.mean + (w.sd || 0);
  let [a, b] = [Math.min(lo, w.mean), Math.max(hi, w.mean)];
  if (typeof mark === 'number') [a, b] = [Math.min(a, mark), Math.max(b, mark)];
  if (!(b > a)) [a, b] = [a - 0.5, b + 0.5];
  const pad = (b - a) * 0.08;
  [a, b] = [a - pad, b + pad];
  const W = 140;
  const H = 16;
  const x = v => ((v - a) / (b - a)) * W;
  const svg = svgEl('svg', { viewBox: `0 0 ${W} ${H}`, width: W, height: H, class: 'dist', role: 'img' });
  const title = svgEl('title');
  title.textContent = q
    ? `q05 ${sfmt(w.q05)} · q25 ${sfmt(w.q25)} · median ${sfmt(w.median)} · q75 ${sfmt(w.q75)} · q95 ${sfmt(w.q95)}`
    : `mean ${sfmt(w.mean)} ± sd ${sfmt(w.sd)}`;
  svg.append(title);
  svg.append(svgEl('line', { x1: x(lo), x2: x(hi), y1: H / 2, y2: H / 2, class: 'whisker' }));
  if (q) {
    svg.append(svgEl('rect', { x: x(w.q25), y: 3, width: Math.max(1, x(w.q75) - x(w.q25)), height: H - 6, class: 'box' }));
    svg.append(svgEl('line', { x1: x(w.median), x2: x(w.median), y1: 2, y2: H - 2, class: 'median' }));
  }
  svg.append(svgEl('circle', { cx: x(w.mean), cy: H / 2, r: 2.5, class: 'mean' }));
  if (typeof mark === 'number') {
    svg.append(svgEl('path', { d: `M${x(mark)} 0 l-3 -0 l3 5 l3 -5 z M${x(mark)} ${H} l-3 0 l3 -5 l3 5 z`, class: 'mark' }));
  }
  return svg;
}

// A curve along the normalised arc length, with ±1 sd band when present.
function curveSvg(c) {
  const m = c.mean || [];
  if (m.length < 2) return null;
  const sd = c.sd || [];
  const lo = Math.min(...m.map((v, i) => v - (sd[i] || 0)));
  const hi = Math.max(...m.map((v, i) => v + (sd[i] || 0)));
  const [W, H] = [140, 32];
  const x = i => (i / (m.length - 1)) * W;
  const y = v => H - 2 - ((v - lo) / Math.max(hi - lo, 1e-9)) * (H - 4);
  const svg = svgEl('svg', { viewBox: `0 0 ${W} ${H}`, width: W, height: H, class: 'dist', role: 'img' });
  if (sd.length === m.length) {
    const up = m.map((v, i) => `${x(i)},${y(v + sd[i])}`);
    const down = m.map((v, i) => `${x(i)},${y(v - sd[i])}`).reverse();
    svg.append(svgEl('polygon', { points: [...up, ...down].join(' '), class: 'box' }));
  }
  svg.append(svgEl('polyline', { points: m.map((v, i) => `${x(i)},${y(v)}`).join(' '), class: 'whisker', fill: 'none' }));
  return svg;
}

// The points of a shape model, mean ± 2 sd along each mode (the envelope).
function shapeLines(shape) {
  const mean = shape?.mean;
  if (!Array.isArray(mean) || !mean.length) return null;
  const env = [];
  for (const m of shape.modes || []) {
    const s = Math.sqrt(Math.max(m.variance || 0, 0));
    if (!s || !Array.isArray(m.vector) || m.vector.length !== mean.length) continue;
    for (const k of [-2, 2]) env.push(mean.map((p, i) => [p[0] + k * s * m.vector[i][0], p[1] + k * s * m.vector[i][1]]));
  }
  return { mean, env };
}

// Mean strokes of one allograph or mark, y up, with baseline and x-height,
// and the light envelope of the variation modes (dashed: between writers).
function shapeSvg(shapes, height = 72, guides = true) {
  const drawn = [];
  for (const shape of shapes) {
    const own = shapeLines(shape);
    if (!own) continue;
    drawn.push({ ...own, between: shapeLines(shape.between) });
  }
  if (!drawn.length) return null;
  let [x0, x1, y0, y1] = guides ? [Infinity, -Infinity, -0.6, 1] : [Infinity, -Infinity, Infinity, -Infinity];
  for (const d of drawn) {
    for (const line of [d.mean, ...d.env, ...(d.between ? [d.between.mean, ...d.between.env] : [])]) {
      for (const p of line) {
        x0 = Math.min(x0, p[0]); x1 = Math.max(x1, p[0]);
        y0 = Math.min(y0, p[1]); y1 = Math.max(y1, p[1]);
      }
    }
  }
  const pad = 0.15;
  const [w, h] = [Math.max(x1 - x0, 0.2) + 2 * pad, Math.max(y1 - y0, 0.2) + 2 * pad];
  const svg = svgEl('svg', {
    viewBox: `${x0 - pad} ${-y1 - pad} ${w} ${h}`, width: Math.round(height * w / h), height, role: 'img', class: 'glyph',
  });
  if (guides) {
    for (const y of [0, -1]) svg.append(svgEl('line', { x1: x0 - pad, x2: x1 + pad, y1: y, y2: y, class: 'guide' }));
  }
  const poly = (line, cls) => svgEl('polyline', {
    points: line.map(p => `${p[0]},${-p[1]}`).join(' '), fill: 'none', stroke: 'currentColor', class: cls,
  });
  for (const d of drawn) {
    for (const e of d.between?.env || []) svg.append(poly(e, 'envelope between'));
    for (const e of d.env) svg.append(poly(e, 'envelope'));
  }
  for (const d of drawn) svg.append(poly(d.mean, 'stroke'));
  return svg;
}

// ---------------------------------------------------------------------------
// Tables.

// A table whose header cells may sort it: `cols` is a list of { label, key }
// (key: a function giving the sort value of a row, or nothing).
function sortableTable(cols, rows, renderRow, initial) {
  const table = el('table', undefined, 'stats');
  const tr = table.createTHead().insertRow();
  const body = table.createTBody();
  let state = initial || { col: -1, dir: 1 };
  const draw = () => {
    const sorted = rows.slice();
    const key = cols[state.col]?.key;
    if (key) {
      sorted.sort((a, b) => {
        const [x, y] = [key(a), key(b)];
        return (x < y ? -1 : x > y ? 1 : 0) * state.dir;
      });
    }
    body.replaceChildren();
    for (const r of sorted) renderRow(body.insertRow(), r);
    cols.forEach((c, i) => {
      const th = tr.cells[i];
      if (c.key) th.setAttribute('aria-sort', i === state.col ? (state.dir > 0 ? 'ascending' : 'descending') : 'none');
    });
  };
  cols.forEach((c, i) => {
    const th = el('th');
    if (c.key) {
      const b = el('button', c.label, 'sort');
      b.type = 'button';
      b.title = t('sortHint');
      b.addEventListener('click', () => {
        state = { col: i, dir: state.col === i ? -state.dir : (i === 0 ? 1 : -1) };
        draw();
      });
      th.append(b);
    } else {
      th.textContent = c.label;
    }
    tr.append(th);
  });
  draw();
  return { table, redraw: newRows => { rows = newRows; draw(); } };
}

// Context of a drawing: { population: bool, writers: {path: count},
// compare: {path: {value, z, percentile}} }.
function summaryColumns(ctx) {
  const cols = ctx.population
    ? [t('colMeasure'), t('colPooled'), t('colCi'), t('colWithin'), t('colBetween'), t('colDist'), t('colCoverage'), 'n', t('colStatus')]
    : [t('colMeasure'), t('colEstimate'), t('colCi'), t('colSd'), t('colDist'), t('colCoverage'), 'n', t('colStatus')];
  if (ctx.compare) cols.push(t('colWriterValue'), t('colZ'), t('colPercentile'));
  return cols;
}

function summaryRow(row, label, s, path, ctx) {
  const unavailable = !s || s.status === 'unavailable';
  if (unavailable) row.className = 'unavailable';
  else if (s.status === 'low_n') row.className = 'low-n';
  const name = cell(row, '');
  name.append(label);
  if (s?.unit && s.unit !== '1') name.append(el('span', ` (${s.unit})`, 'muted'));
  const w = s?.within;
  cell(row, centreText(w));
  cell(row, ciText(s));
  cell(row, typeof w?.sd === 'number' ? sfmt(w.sd) : '–');
  const cmp = ctx.compare?.[path];
  if (ctx.population) {
    const b = s?.between;
    cell(row, b && typeof b.mean === 'number' ? `${sfmt(b.mean)} ± ${sfmt(b.sd)}` : centreText(b));
    const d = cell(row, '');
    const svg = distSvg(b, cmp?.value);
    if (svg) d.append(svg);
  } else {
    const d = cell(row, '');
    const svg = distSvg(w);
    if (svg) d.append(svg);
  }
  cell(row, typeof s?.coverage === 'number' ? `${(100 * s.coverage).toFixed(0)} %` : '–');
  cell(row, nText(s, ctx.writers?.[path]));
  cell(row, statusLabel(s));
  if (ctx.compare) {
    cell(row, cmp ? sfmt(cmp.value) : '–');
    cell(row, cmp && typeof cmp.z === 'number' ? cmp.z.toFixed(2) : '–', cmp && Math.abs(cmp.z) >= 2 ? 'far' : '');
    cell(row, cmp && typeof cmp.percentile === 'number' ? `${cmp.percentile.toFixed(0)}` : '–');
  }
}

function summaryTable(rows, ctx) {
  const table = el('table', undefined, 'stats');
  const tr = table.createTHead().insertRow();
  for (const h of summaryColumns(ctx)) tr.append(el('th', h));
  const body = table.createTBody();
  for (const [label, s, path] of rows) summaryRow(body.insertRow(), label, s, path, ctx);
  return table;
}

// Summaries, curves and shapes of a group (layout, kinematics, pressure,
// tilt, maths), with their path from the section.
function walk(obj, path, out) {
  for (const [k, v] of Object.entries(obj || {})) {
    if (!v || typeof v !== 'object' || Array.isArray(v)) continue;
    const p = `${path}/${k}`;
    if (Array.isArray(v.mean) && typeof v.mean[0] === 'number') out.curves.push([p, v]);
    else if (Array.isArray(v.mean) || v.parameterisation) out.shapes.push([p, v]);
    else if ('status' in v) out.rows.push([p, v]);
    else walk(v, p, out);
  }
  return out;
}

function groupSection(body, title, keys, p, ctx) {
  body.append(el('h3', t(title)));
  let any = false;
  for (const key of keys) {
    const found = walk(p[key], key, { rows: [], curves: [], shapes: [] });
    if (found.rows.length) {
      body.append(summaryTable(found.rows.map(([path, s]) => [path, s, path]), ctx));
      any = true;
    }
    for (const [path, c] of found.curves) {
      const fig = el('figure', undefined, 'curve');
      const svg = curveSvg(c);
      if (svg) fig.append(svg);
      fig.append(el('figcaption', `${path} · ${statusLabel(c)} · n ${c.n ?? '–'}`));
      body.append(fig);
      any = true;
    }
    for (const [path, s] of found.shapes) {
      const fig = el('figure', undefined, 'curve');
      const svg = shapeSvg([s], 56, false);
      if (svg) fig.append(svg);
      fig.append(el('figcaption', `${path} · ${statusLabel(s)}`));
      body.append(fig);
      any = true;
    }
  }
  if (!any) body.append(el('p', t('noEntry'), 'muted'));
}

// ---------------------------------------------------------------------------
// Sections.

function counts(c) {
  const e = Object.entries(c || {});
  return e.length ? e.map(([k, v]) => `${k} ${v}`).join(', ') : '–';
}

function frameSection(body, p) {
  body.append(el('h3', t('secFrame')));
  const dl = el('dl', undefined, 'frame');
  const add = (k, v) => dl.append(el('dt', k), el('dd', v));
  const input = p.input || {};
  const tool = p.tool || {};
  add(t('frameScope'), p.scope || '–');
  if (p.population) add(t('framePopulation'), `${p.population.writers} (${p.population.method})`);
  add(t('frameCreated'), p.created || '–');
  add(t('frameTool'), `${tool.name || '–'} ${tool.version || ''}${tool.commit ? ` (${tool.commit})` : ''} · ${p.catalogue || ''}`);
  add(t('frameParameters'), counts(tool.parameters));
  add(t('frameFrame'), counts(p.frame));
  add(t('frameInput'), `${input.files ?? '–'} ${t('captures').toLowerCase()} · ${input.samples ?? '–'} ${t('samplesUsed')} · ` +
    `${input.strokes ?? '–'} ${t('frameStrokes')} · ${input.characters ?? '–'} ${t('frameCharacters')} · ${t('alignmentOutcome')} ${input.alignment ?? '–'}`);
  add(t('frameChannels'), counts(input.channels));
  add(t('frameExcluded'), counts(input.excluded));
  add(t('frameLanguages'), counts(input.languages));
  add(t('frameDevices'), counts(input.devices));
  add(t('frameInputMethods'), counts(input.input_methods));
  add(t('frameRulings'), counts(input.rulings));
  body.append(dl);
}

function measuresSection(body, p, ctx) {
  body.append(el('h3', t('secMeasures')), el('p', t('distNote'), 'muted'));
  const byLevel = {};
  for (const [k, s] of Object.entries(p.measures || {})) (byLevel[s.level || k.split('.')[0]] ||= []).push([k, s]);
  const table = el('table', undefined, 'stats');
  const tr = table.createTHead().insertRow();
  const cols = summaryColumns(ctx);
  for (const h of cols) tr.append(el('th', h));
  for (const [level, list] of Object.entries(byLevel)) {
    const tbody = table.createTBody();
    const head = tbody.insertRow();
    const th = el('th', level, 'level');
    th.colSpan = cols.length;
    head.append(th);
    for (const [k, s] of list) {
      const label = el('span', strings[lang][`m-${k}`] ?? k);
      label.title = k;
      summaryRow(tbody.insertRow(), label, s, `measures/${k}`, ctx);
    }
  }
  body.append(table);
}

function lettersSection(body, p, ctx) {
  body.append(el('h3', t('secLetters')));
  const letters = Object.entries(p.letters || {});
  if (!letters.length) {
    const reason = p.input && !p.input.text_aligned ? reasonText('no_text_alignment') : t('noEntry');
    body.append(el('p', `${t('status-unavailable')}: ${reason}`, 'muted unavailable'));
    return;
  }
  const { table } = sortableTable(
    [
      { label: t('colChar'), key: r => r[0] },
      { label: t('colClass'), key: r => r[1].class || '' },
      { label: 'n', key: r => r[1].n || 0 },
      { label: t('colStatus'), key: r => r[1].status },
      { label: t('colAllographs'), key: r => Object.keys(r[1].allographs || {}).length },
    ],
    letters,
    (row, [c, e]) => {
      if (e.status !== 'ok') row.className = e.status === 'unavailable' ? 'unavailable' : 'low-n';
      cell(row, c, 'char');
      cell(row, e.class || '–');
      cell(row, nText(e, ctx.writers?.[`letters/${c}`]));
      cell(row, statusLabel(e));
      const a = Object.entries(e.allographs || {});
      cell(row, a.length ? `${a.length}: ${a.map(([k, v]) => `${k} ${sfmt(v.frequency)} (n ${v.n})`).join(', ')}` : '0');
    },
    { col: 0, dir: 1 },
  );
  body.append(table);
  body.append(el('p', t('envelopeNote'), 'muted'));
  if (ctx.population) body.append(el('p', t('betweenEnvelopeNote'), 'muted'));
  const gallery = el('div', undefined, 'style-gallery');
  for (const [c, entry] of letters) {
    for (const [name, a] of Object.entries(entry.allographs || {})) {
      const svg = shapeSvg((a.strokes || []).map(s => s.shape).filter(Boolean));
      if (!svg) continue;
      const fig = el('figure');
      fig.append(svg, el('figcaption', `${c} · ${name} · n ${a.n} · ${sfmt(a.frequency)}`));
      gallery.append(fig);
    }
  }
  if (gallery.childElementCount) body.append(gallery);
}

function marksSection(body, p, ctx) {
  body.append(el('h3', t('secMarks')));
  const marks = Object.entries(p.marks || {});
  if (!marks.length) {
    const reason = p.input && !p.input.text_aligned ? reasonText('no_text_alignment') : t('noEntry');
    body.append(el('p', `${t('status-unavailable')}: ${reason}`, 'muted unavailable'));
    return;
  }
  const table = el('table', undefined, 'stats');
  const tr = table.createTHead().insertRow();
  for (const h of ['', t('colShape'), 'n', t('colStatus'), t('colPosition'), t('colTiming')]) tr.append(el('th', h));
  const tbody = table.createTBody();
  for (const [k, m] of marks) {
    const row = tbody.insertRow();
    if (m.status !== 'ok') row.className = m.status === 'unavailable' ? 'unavailable' : 'low-n';
    cell(row, k);
    const shape = cell(row, '');
    const svg = m.shape && shapeSvg([m.shape], 40, false);
    if (svg) shape.append(svg);
    cell(row, nText(m, ctx.writers?.[`marks/${k}`]));
    cell(row, statusLabel(m));
    cell(row, `${centreText(m.position?.dx?.within)}, ${centreText(m.position?.dy?.within)}`);
    cell(row, centreText(m.timing?.within));
  }
  body.append(table);
}

function joinsSection(body, p, ctx) {
  body.append(el('h3', t('secJoins')));
  const all = Object.entries(p.joins || {});
  if (!all.length) {
    const reason = p.input && !p.input.text_aligned ? reasonText('no_text_alignment') : t('noEntry');
    body.append(el('p', `${t('status-unavailable')}: ${reason}`, 'muted unavailable'));
    return;
  }
  const label = el('label', undefined, 'inline');
  const only = el('input');
  only.type = 'checkbox';
  only.checked = true;
  label.append(only, ` ${t('onlyN5')}`);
  body.append(label);
  const pconnect = j => j.p_connect?.within?.mean ?? -1;
  const cols = [
    { label: t('colPair'), key: r => r[0] },
    { label: t('colPconnect'), key: r => pconnect(r[1]) },
    { label: 'n', key: r => r[1].n || 0 },
    { label: t('colExit'), key: r => r[1].exit_height?.within?.mean ?? -1 },
    { label: t('colEntry'), key: r => r[1].entry_height?.within?.mean ?? -1 },
    { label: t('colStatus') },
  ];
  if (ctx.compare) cols.push({ label: `${t('colWriterValue')} p, z` });
  const render = (row, [k, j]) => {
    if (j.status !== 'ok') row.className = j.status === 'unavailable' ? 'unavailable' : 'low-n';
    cell(row, k, 'char');
    const pc = j.p_connect;
    const b = ctx.population && pc?.between ? ` · ${t('colBetween')} ${sfmt(pc.between.mean)} ± ${sfmt(pc.between.sd)}` : '';
    cell(row, `${centreText(pc?.within)}${b}`);
    cell(row, nText(j, ctx.writers?.[`joins/${k}`]));
    cell(row, centreText(j.exit_height?.within));
    cell(row, centreText(j.entry_height?.within));
    cell(row, statusLabel(j));
    if (ctx.compare) {
      const c = ctx.compare[`joins/${k}/p_connect`];
      cell(row, c ? `${sfmt(c.value)}, ${typeof c.z === 'number' ? c.z.toFixed(2) : '–'}` : '–');
    }
  };
  const pick = cls => all.filter(([k, j]) => k.includes('>') === cls && (!only.checked || (j.n || 0) >= 5));
  const pairs = sortableTable(cols, pick(false), render, { col: 2, dir: -1 });
  const classes = sortableTable(cols, pick(true), render, { col: 2, dir: -1 });
  only.addEventListener('change', () => { pairs.redraw(pick(false)); classes.redraw(pick(true)); });
  body.append(el('h4', t('bigrams')), pairs.table, el('h4', t('classPairs')), classes.table);
}

// The whole profile (an individual one, or a population with `ctx.population`).
function drawStats(target, p, ctx = {}) {
  target.replaceChildren();
  frameSection(target, p);
  measuresSection(target, p, ctx);
  lettersSection(target, p, ctx);
  marksSection(target, p, ctx);
  joinsSection(target, p, ctx);
  groupSection(target, 'secLayout', ['layout'], p, ctx);
  groupSection(target, 'secKinematics', ['kinematics'], p, ctx);
  groupSection(target, 'secPressure', ['pressure', 'tilt'], p, ctx);
  groupSection(target, 'secMath', ['math'], p, ctx);
}

// ---------------------------------------------------------------------------
// Set of writers (ADR 0043, 3.11): pooled on the server, in memory, from the
// stored profiles of allowed writers. The export is a download from 5
// writers, asked for explicitly; nothing is kept on the server.

let population = null; // { writers, compare, data }

function populationHash(writers, compare) {
  const q = new URLSearchParams({ writers: writers.join(',') });
  if (compare) q.set('compare', compare);
  return `#/population?${q}`;
}

// The checkbox column of the writer list and its button.
function populationPicker(row, w) {
  const td = row.insertCell();
  if (w.refusal || !w.profile) return;
  const box = el('input');
  box.type = 'checkbox';
  box.value = w.id;
  box.className = 'population-pick';
  box.setAttribute('aria-label', `${t('selectCol')} ${w.own ? t('ownInk') : w.id}`);
  td.append(box);
}

function openPopulation() {
  const ids = [...document.querySelectorAll('.population-pick:checked')].map(b => b.value);
  if (ids.length < 2) {
    $('styles-error').textContent = t('populationPickTwo');
    return;
  }
  location.hash = populationHash(ids);
}

function populationPost(path, body) {
  return api(path, {
    method: 'POST',
    headers: headers({ 'X-CSRF-Token': csrf, 'Content-Type': 'application/json' }),
    body: JSON.stringify(body),
  });
}

async function populationPage(params) {
  const writers = (params.get('writers') || '').split(',').filter(Boolean);
  const compare = params.get('compare') || '';
  population = null;
  $('population-error').textContent = '';
  $('population-state').textContent = '';
  $('population-body').replaceChildren();
  $('population-export').hidden = true;
  $('population-writers').textContent = writers.map(id => (id === 'own' ? t('ownInk') : id)).join(', ') || '–';
  const select = $('population-compare');
  select.replaceChildren(el('option', t('populationNone')));
  select.firstChild.value = '';
  try {
    const list = await api('api/style/writers', { headers: headers() });
    for (const w of list.writers.filter(w => !w.refusal && w.profile)) {
      const o = el('option', `${w.own ? t('ownInk') : w.id} · ${writers.includes(w.id) ? t('inSet') : t('notInSet')}`);
      o.value = w.id;
      select.append(o);
    }
    select.value = compare;
    const data = await populationPost('api/style/population', { writers, compare: compare || null });
    population = { writers, compare, data };
    $('population-export').hidden = !data.exportable;
    if (!data.exportable) $('population-state').textContent = t('populationTooFew').replace('{n}', data.min_writers);
    drawStats($('population-body'), data.profile, {
      population: true, writers: data.contributors, compare: data.comparison?.values || null,
    });
  } catch (e) {
    $('population-error').textContent = e.message;
  }
}

// A local file, asked for explicitly, from the server's export (5 writers or more).
async function populationExport() {
  if (!population?.data?.exportable) return;
  $('population-error').textContent = '';
  try {
    const file = await populationPost('api/style/population/export', { writers: population.writers });
    const blob = new Blob([JSON.stringify(file, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = el('a');
    a.href = url;
    a.download = `style-population-${population.writers.length}-writers.json`;
    document.body.append(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  } catch (e) {
    $('population-error').textContent = e.message;
  }
}

document.addEventListener('DOMContentLoaded', () => {
  $('population-open').addEventListener('click', openPopulation);
  $('population-export').addEventListener('click', populationExport);
  $('population-compare').addEventListener('change', event => {
    if (population) location.hash = populationHash(population.writers, event.target.value);
  });
});
