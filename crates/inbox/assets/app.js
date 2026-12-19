// Private page of inkinbox: upload, captures, analysis and routing. No
// dependency, no build step, no outbound request: every URL is relative to
// the page's <base>, so it works at the root of a hostname and under a
// sub-path. Ink comes from authenticated endpoints only and is shown through
// blob: URLs, never through a path.
'use strict';

const strings = {
  en: {
    other: 'Français', title: 'InkCommons intake', login: 'Sign in',
    loginHelp: 'Paste the upload token. It stays in this tab only.', token: 'Token', signIn: 'Sign in',
    upload: 'Upload capture ZIPs', drop: 'Drop ZIPs here, or', choose: 'choose files', file: 'File',
    status: 'Status', samples: 'Samples', reasons: 'Reasons', destination: 'Folder', recent: 'Recent ingests',
    at: 'Time (UTC)', kind: 'Kind', uses: 'Uses', input: 'Input', by: 'By',
    privacy: 'Private service. Nothing leaves this machine. Publication of any ink needs a separate explicit go.',
    accepted: 'accepted', quarantined: 'quarantined', rejected: 'rejected', sending: 'sending…',
    signedIn: 'Signed in as', badToken: 'Sign-in failed', none: 'none', evaluation: 'evaluation',
    training: 'training', totals: 'Accepted samples', zips: 'ZIPs',
    signOut: 'Sign out', forget: 'Forget token',
    intake: 'Intake', captures: 'Captures', capture: 'Capture', set: 'Set', analysed: 'Analysed', back: '← Captures',
    analysis: 'Analysis', analyse: 'Analyse', model: 'Model', exact: 'Exact', inNbest: 'In n-best',
    byType: 'By reading type', errorTypes: 'Error types', routing: 'Routing', applyTo: 'Apply to',
    selectedSamples: 'selected samples', allSamples: 'the whole capture', split: 'Split', chooseSplit: 'choose…',
    note: 'Note', routeEval: 'Evaluate', routeTrain: 'Mark for training', routeExclude: 'Exclude',
    routeClear: 'Clear route', selectPage: 'Select this page', page: 'Page', previous: '←', next: '→',
    unreadable: 'not a capture inkinbox can read', legacy: 'filed by hand', yes: 'yes', no: 'no',
    type: 'Type', list: 'List / set', licence: 'Licence', inputMethod: 'Input method', guessed: 'page guessed',
    device: 'Device', language: 'Language', guides: 'Guides', pressure: 'Pressure range', counts: 'Counts',
    run: 'Evaluate run', readingTypes: 'Reading types', source: 'Source', own: 'maintainer’s own ink (private)',
    notListed: 'not in SHA256SUMS', listed: 'SHA-256 verified', extracted: 'extracted files',
    confirmed: 'confirmed', strokes: 'strokes', withGuides: 'samples with guides', xHeight: 'x-height',
    prompt: 'Prompt', reference: 'Reference', stored: 'Stored reading', adapted: 'Adapted reading',
    route: 'Route', noRoute: 'no route', queued: 'queued…', running: 'running', done: 'done', failed: 'failed',
    stale: 'Results were made with other models or bytes: analyse again.', notReady: 'Models not ready:',
    finished: 'finished', noSelection: 'Select samples first, or apply to the whole capture.',
    needSplit: 'Choose the evaluation split explicitly.',
    testWarning: 'The test split is read ONCE only, for a final report. Samples put there must not be ' +
      'looked at, tuned on or analysed again. Put them in the test split?',
    analyseTestWarning: 'This capture holds test split samples, which are read once only. Analysing it ' +
      'counts as that reading. Analyse anyway?',
    saved: 'Recorded', samplesRouted: 'samples', ink: 'Ink', missing: 'missing', extra: 'extra',
    expected: 'expected', mathMetric: 'Token error rate', cer: 'CER', notAnalysed: 'not analysed',
    allowedEval: 'Evaluation allowed', allowedTrain: 'Training allowed', forbidden: 'not allowed',
    priorOn: 'LaTeX prior on, weight',
  },
  fr: {
    other: 'English', title: 'Réception InkCommons', login: 'Connexion',
    loginHelp: 'Collez le jeton d’envoi. Il reste dans cet onglet seulement.', token: 'Jeton', signIn: 'Se connecter',
    upload: 'Envoyer des ZIP de capture', drop: 'Déposez des ZIP ici, ou', choose: 'choisissez des fichiers',
    file: 'Fichier', status: 'État', samples: 'Échantillons', reasons: 'Motifs', destination: 'Dossier',
    recent: 'Réceptions récentes', at: 'Heure (UTC)', kind: 'Type', uses: 'Usages', input: 'Saisie', by: 'Par',
    privacy: 'Service privé. Rien ne quitte cette machine. Toute publication d’encre demande un accord explicite à part.',
    accepted: 'accepté', quarantined: 'en quarantaine', rejected: 'refusé', sending: 'envoi…',
    signedIn: 'Connecté en tant que', badToken: 'Échec de connexion', none: 'aucun', evaluation: 'évaluation',
    training: 'entraînement', totals: 'Échantillons acceptés', zips: 'ZIP',
    signOut: 'Se déconnecter', forget: 'Changer de jeton',
    intake: 'Réception', captures: 'Captures', capture: 'Capture', set: 'Jeu', analysed: 'Analysée',
    back: '← Captures', analysis: 'Analyse', analyse: 'Analyser', model: 'Modèle', exact: 'Exacts',
    inNbest: 'Dans les n meilleures', byType: 'Par type de lecture', errorTypes: 'Types d’erreurs',
    routing: 'Orientation', applyTo: 'Appliquer à', selectedSamples: 'aux échantillons cochés',
    allSamples: 'à toute la capture', split: 'Partition', chooseSplit: 'choisir…', note: 'Note',
    routeEval: 'Évaluer', routeTrain: 'Marquer pour l’entraînement', routeExclude: 'Exclure',
    routeClear: 'Retirer l’orientation', selectPage: 'Cocher cette page', page: 'Page', previous: '←', next: '→',
    unreadable: 'pas une capture lisible par inkinbox', legacy: 'classée à la main', yes: 'oui', no: 'non',
    type: 'Type', list: 'Liste / jeu', licence: 'Licence', inputMethod: 'Mode de saisie', guessed: 'deviné par la page',
    device: 'Appareil', language: 'Langue', guides: 'Guides', pressure: 'Plage de pression', counts: 'Comptes',
    run: 'Passe Évaluer', readingTypes: 'Types de lecture', source: 'Source',
    own: 'encre du mainteneur (privée)', notListed: 'absent de SHA256SUMS', listed: 'SHA-256 vérifié',
    extracted: 'fichiers extraits', confirmed: 'confirmés', strokes: 'traits', withGuides: 'échantillons avec guides',
    xHeight: 'hauteur d’x', prompt: 'Consigne', reference: 'Référence', stored: 'Lecture enregistrée',
    adapted: 'Lecture adaptée', route: 'Orientation', noRoute: 'aucune', queued: 'en file…', running: 'en cours',
    done: 'terminée', failed: 'échec',
    stale: 'Résultats faits avec d’autres modèles ou d’autres octets : relancez l’analyse.',
    notReady: 'Modèles non prêts :', finished: 'terminée le',
    noSelection: 'Cochez des échantillons, ou appliquez à toute la capture.',
    needSplit: 'Choisissez explicitement la partition d’évaluation.',
    testWarning: 'La partition test ne se lit qu’UNE fois, pour un rapport final. Ses échantillons ne doivent ' +
      'plus être regardés, ni servir de réglage, ni être réanalysés. Les mettre en test ?',
    analyseTestWarning: 'Cette capture contient des échantillons de la partition test, qui ne se lisent ' +
      'qu’une fois. L’analyser compte comme cette lecture. Analyser quand même ?',
    saved: 'Enregistré', samplesRouted: 'échantillons', ink: 'Encre', missing: 'manquant', extra: 'en trop',
    expected: 'attendu', mathMetric: 'Taux d’erreur sur les jetons', cer: 'CER', notAnalysed: 'non analysée',
    allowedEval: 'Évaluation permise', allowedTrain: 'Entraînement permis', forbidden: 'non permis',
    priorOn: 'a priori LaTeX activé, poids',
  },
};

// Error categories of the analysis, shown as short labels.
const categories = {
  en: {
    accent_lost: 'accent lost', accent_added: 'accent added', accent_wrong: 'wrong accent', case: 'case',
    case_and_accent: 'case and accent', digit: 'wrong digit', letter: 'wrong letter', symbol: 'wrong symbol',
    space: 'space', missing_letter: 'missing letter', missing_digit: 'missing digit',
    missing_symbol: 'missing symbol', missing_space: 'missing space', extra_letter: 'extra letter',
    extra_digit: 'extra digit', extra_symbol: 'extra symbol', extra_space: 'extra space',
    token_missing: 'missing token', token_extra: 'extra token', token_wrong: 'wrong token',
  },
  fr: {
    accent_lost: 'accent perdu', accent_added: 'accent ajouté', accent_wrong: 'mauvais accent', case: 'casse',
    case_and_accent: 'casse et accent', digit: 'chiffre faux', letter: 'lettre fausse', symbol: 'symbole faux',
    space: 'espace', missing_letter: 'lettre manquante', missing_digit: 'chiffre manquant',
    missing_symbol: 'symbole manquant', missing_space: 'espace manquante', extra_letter: 'lettre en trop',
    extra_digit: 'chiffre en trop', extra_symbol: 'symbole en trop', extra_space: 'espace en trop',
    token_missing: 'jeton manquant', token_extra: 'jeton en trop', token_wrong: 'jeton faux',
  },
};

let lang = (sessionStorage.getItem('lang') || navigator.language || 'en').startsWith('fr') ? 'fr' : 'en';
let token = sessionStorage.getItem('token') || '';
let csrf = '';
let signedIn = false;
let blobs = [];
let poll = null;
let current = null; // the capture page shown
const selected = new Set();
const t = key => strings[lang][key] ?? key;
const cat = key => categories[lang][key] ?? key;
const $ = id => document.getElementById(id);
// `m8.11-math-preview+prior-0.25` is the maths model with the M8.11c LaTeX prior on.
const modelName = tag => {
  const m = /^(.*)\+prior-([0-9.]+)$/.exec(tag);
  return m ? `${m[1]} + ${t('priorOn')} ${m[2]}` : tag;
};
const pct = x => (typeof x === 'number' ? `${(100 * x).toFixed(2)} %` : '');

function translate() {
  document.documentElement.lang = lang;
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = t(el.dataset.i18n);
}

function el(tag, text, cls) {
  const e = document.createElement(tag);
  if (text !== undefined && text !== null) e.textContent = text;
  if (cls) e.className = cls;
  return e;
}

function cell(row, text, cls) {
  const td = row.insertCell();
  td.textContent = text ?? '';
  if (cls) td.className = cls;
  return td;
}

function headers(extra = {}) {
  return token ? { 'X-Ingest-Token': token, ...extra } : extra;
}

async function api(path, options = {}) {
  const response = await fetch(path, { credentials: 'same-origin', cache: 'no-store', ...options });
  const body = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(body.error || response.status);
  return body;
}

function uses(u) {
  if (!u) return '';
  const list = [u.evaluation && t('evaluation'), u.training && t('training')].filter(Boolean);
  return list.length ? list.join(' + ') : t('none');
}

// ---------------------------------------------------------------------------
// Session and views.

function show(view) {
  for (const id of ['upload', 'list', 'detail']) $(id).hidden = id !== view;
}

async function session() {
  try {
    const s = await api('api/session', { headers: headers() });
    csrf = s.csrf;
    signedIn = true;
    $('who').textContent = `${t('signedIn')} ${s.user}`;
    $('login').hidden = true;
    $('views').hidden = false;
    $('login-error').textContent = '';
    $('forget').hidden = !token;
    if (s.logout_url) {
      $('logout').href = s.logout_url;
      $('logout').hidden = false;
    }
    await route();
  } catch (e) {
    signedIn = false;
    $('login').hidden = false;
    $('views').hidden = true;
    show(null);
    $('forget').hidden = true;
    if (token) $('login-error').textContent = `${t('badToken')}: ${e.message}`;
  }
}

function parseHash() {
  const hash = location.hash.replace(/^#/, '') || '/';
  const [path, query = ''] = hash.split('?');
  const params = new URLSearchParams(query);
  return { path, page: Math.max(1, parseInt(params.get('page') || '1', 10) || 1) };
}

async function route() {
  if (!signedIn) return;
  stopPolling();
  const { path, page } = parseHash();
  if (path === '/captures') {
    show('list');
    await captureList(page).catch(e => { $('list-pager').textContent = e.message; });
  } else if (path.startsWith('/capture/')) {
    show('detail');
    await capturePage(decodeURIComponent(path.slice('/capture/'.length)), page);
  } else {
    show('upload');
    await recent().catch(() => {});
  }
}

function pager(target, page, pages, href) {
  target.replaceChildren();
  if (pages <= 1) return;
  const link = (label, p) => {
    if (p < 1 || p > pages || p === page) return el('span', label);
    const a = el('a', label);
    a.href = href(p);
    return a;
  };
  target.append(link(t('previous'), page - 1), ` ${t('page')} ${page} / ${pages} `, link(t('next'), page + 1));
}

// ---------------------------------------------------------------------------
// Intake view.

function folderLink(destination) {
  if (destination && destination.startsWith('captures/')) {
    const a = el('a', destination);
    a.href = `#/capture/${encodeURIComponent(destination.slice('captures/'.length))}`;
    return a;
  }
  return document.createTextNode(destination || '');
}

async function recent() {
  const data = await api('api/recent', { headers: headers() });
  const body = $('recent').tBodies[0];
  body.replaceChildren();
  for (const e of data.entries) {
    const row = body.insertRow();
    cell(row, (e.at || '').replace('T', ' ').replace('Z', ''));
    cell(row, t(e.status), e.status);
    cell(row, e.kind);
    cell(row, e.samples);
    cell(row, uses(e.uses));
    cell(row, e.input);
    cell(row, e.uploaded_by);
    const last = cell(row, '');
    if (e.destination) last.append(folderLink(e.destination));
    else last.textContent = (e.reasons || []).join('; ');
  }
  const totals = $('totals');
  totals.replaceChildren();
  const groups = data.samples_accepted || {};
  totals.append(el('p', `${t('totals')} — ${t('zips')}: ${groups.zips?.accepted ?? 0}`));
  for (const group of ['kind', 'uses', 'input']) {
    totals.append(el('span', `${t(group)}: ` +
      Object.entries(groups[group] || {}).map(([k, v]) => `${k} ${v}`).join(', ')));
  }
}

async function send(files) {
  const table = $('results');
  table.hidden = false;
  for (const file of files) {
    const row = table.tBodies[0].insertRow(0);
    cell(row, file.name);
    const status = cell(row, t('sending'));
    const samples = cell(row, '');
    const reasons = cell(row, '');
    const folder = cell(row, '');
    try {
      const r = await api('api/upload?name=' + encodeURIComponent(file.name), {
        method: 'POST', body: file,
        headers: headers({ 'Content-Type': 'application/zip', 'X-CSRF-Token': csrf }),
      });
      status.textContent = t(r.status);
      status.className = r.status;
      samples.textContent = r.samples ?? '';
      reasons.textContent = (r.reasons || []).join('; ');
      folder.append(folderLink(r.destination));
    } catch (e) {
      status.textContent = t('rejected');
      status.className = 'rejected';
      reasons.textContent = e.message;
    }
  }
  await recent().catch(() => {});
}

// ---------------------------------------------------------------------------
// Captures list.

async function captureList(page) {
  const data = await api(`api/captures?page=${page}`, { headers: headers() });
  const body = $('capture-list').tBodies[0];
  body.replaceChildren();
  for (const c of data.captures) {
    const row = body.insertRow();
    const first = cell(row, '');
    if (c.readable) {
      const a = el('a', c.id);
      a.href = `#/capture/${encodeURIComponent(c.id)}`;
      first.append(a);
      if (c.own) first.append(el('span', ` · ${t('own')}`, 'badge'));
    } else {
      first.append(el('span', `${c.id} — ${t('unreadable')}`, 'muted'));
    }
    cell(row, c.kind ?? (c.legacy ? t('legacy') : ''));
    cell(row, c.set ?? c.list ?? '');
    cell(row, c.samples ?? '');
    cell(row, uses(c.uses));
    cell(row, c.input ?? '');
    cell(row, c.readable ? (c.analysed ? t('yes') : t('no')) : '');
  }
  pager($('list-pager'), data.page, data.pages, p => `#/captures?page=${p}`);
}

// ---------------------------------------------------------------------------
// Capture page.

function revokeBlobs() {
  for (const u of blobs) URL.revokeObjectURL(u);
  blobs = [];
}

function stopPolling() {
  if (poll) clearInterval(poll);
  poll = null;
}

function dl(target, rows) {
  target.replaceChildren();
  for (const [k, v] of rows) {
    if (v === undefined || v === null || v === '') continue;
    target.append(el('dt', t(k)), el('dd', v));
  }
}

function metaRows(m) {
  const input = m.input?.guessed && m.input.guessed !== m.input.method
    ? `${m.input.method} (${t('guessed')}: ${m.input.guessed})` : m.input?.method;
  const guides = m.guides?.samples
    ? `${m.guides.samples} ${t('withGuides')}` +
      (m.guides.x_height ? `, ${t('xHeight')} ${m.guides.x_height.map(x => Math.round(x)).join('–')} px` : '')
    : t('none');
  const run = m.run ? `${m.run.set}: ${m.run.exact}/${m.run.count} ${t('exact').toLowerCase()}, CER ${pct(m.run.cer)}` : null;
  const source = m.source === 'extracted' ? t('extracted') : (m.verified ? t('listed') : t('notListed'));
  const list = [m.list, m.set !== m.list ? m.set : null, m.prompts ? `v${m.prompts.version}` : null,
    m.split ? `(${m.split})` : null, m.draw ? `${m.draw.pool} · ${m.draw.category}` : null].filter(Boolean).join(' · ');
  return [
    ['type', m.kind], ['list', list], ['licence', m.licence ?? t('none')],
    ['uses', uses(m.uses) + (m.own ? ` — ${t('own')}` : '')], ['inputMethod', input],
    ['device', m.device], ['language', m.language], ['guides', guides],
    ['pressure', m.pressure ? `${m.pressure.min.toFixed(3)} – ${m.pressure.max.toFixed(3)}` : t('none')],
    ['counts', `${m.counts.samples} ${t('samples').toLowerCase()}, ${m.counts.confirmed} ${t('confirmed')}, ` +
      `${m.counts.strokes} ${t('strokes')}`],
    ['readingTypes', Object.entries(m.output_types || {}).map(([k, v]) => `${k} ${v}`).join(', ')],
    ['run', run], ['source', source],
  ];
}

function categoryText(cats, limit = 4) {
  return Object.entries(cats || {}).sort((a, b) => b[1] - a[1]).slice(0, limit)
    .map(([k, v]) => `${cat(k)} ${v}`).join(', ');
}

function renderAnalysis(a, data) {
  const button = $('analyse');
  const state = $('analysis-state');
  const status = a.status?.state || 'none';
  const busy = status === 'queued' || status === 'running';
  button.disabled = busy || !a.ready || !a.enabled;
  const progress = $('progress');
  progress.hidden = !busy;
  if (busy) {
    progress.max = Math.max(1, a.status.total || 1);
    progress.value = a.status.done || 0;
  }
  const parts = [];
  if (!a.ready) parts.push(`${t('notReady')} ${a.problem}`);
  if (busy) parts.push(`${t(status)} ${a.status.done ?? 0}/${a.status.total ?? '?'}`);
  else if (status === 'failed') parts.push(`${t('failed')}: ${a.status.error ?? ''}`);
  if (!busy && a.finished) parts.push(`${t('finished')} ${a.finished.replace('T', ' ').replace('Z', ' UTC')}`);
  if (a.aggregates && a.current === false) parts.push(t('stale'));
  if (!a.aggregates && !busy) parts.push(t('notAnalysed'));
  state.textContent = parts.join(' · ');
  state.className = status === 'failed' || a.current === false ? 'error' : '';
  const table = $('aggregates');
  const body = table.tBodies[0];
  body.replaceChildren();
  table.hidden = !a.aggregates;
  $('metric-head').textContent = data.meta.kind === 'math' ? t('mathMetric') : t('cer');
  for (const [model, g] of Object.entries(a.aggregates || {})) {
    const row = body.insertRow();
    cell(row, modelName(model));
    cell(row, g.samples + (g.failed ? ` (+${g.failed} ${t('failed')})` : ''));
    cell(row, `${g.exact}/${g.samples}`);
    cell(row, pct(g.rate));
    cell(row, `${g.in_nbest}/${g.samples}`);
    cell(row, Object.entries(g.by_output_type || {})
      .map(([k, v]) => `${k}: ${v.exact}/${v.samples}, ${pct(v.rate)}`).join(' · '));
    cell(row, categoryText(g.categories, 6));
  }
  return busy;
}

function startPolling(id) {
  stopPolling();
  poll = setInterval(async () => {
    try {
      const a = await api(`api/analysis?id=${encodeURIComponent(id)}`, { headers: headers() });
      const busy = renderAnalysis(a, current);
      if (!busy) {
        stopPolling();
        await route();
      }
    } catch {
      stopPolling();
    }
  }, 1500);
}

function routeText(r) {
  if (!r) return t('noRoute');
  return r.split ? `${r.route} · ${r.split}` : r.route;
}

// The reading, with wrong, extra and missing characters marked.
function diff(segments, top) {
  const p = el('span', null, 'reading');
  if (!segments || !segments.length) {
    p.textContent = top || '∅';
    return p;
  }
  for (const s of segments) {
    if (s.op === '=') p.append(el('span', s.h));
    else if (s.op === 's') {
      const span = el('mark', s.h, `sub ${s.category?.startsWith('accent') ? 'accent' : ''}`);
      span.title = `${cat(s.category)} — ${t('expected')} « ${s.r} »`;
      p.append(span);
    } else if (s.op === 'i') {
      const span = el('mark', s.h, 'ins');
      span.title = cat(s.category);
      p.append(span);
    } else if (s.op === 'd') {
      const span = el('mark', '‸', 'del');
      span.title = `${cat(s.category)} « ${s.r} »`;
      p.append(span);
    }
  }
  return p;
}

function modelBlock(tag, r, kind) {
  const div = el('div', null, 'model');
  if (!r) return div;
  if (r.error) {
    div.append(el('span', `${tag}: ${r.error}`, 'error'));
    return div;
  }
  const head = el('div');
  head.append(el('span', `${modelName(tag)} `, 'tag'), el('span', r.exact ? '✓' : '✗', r.exact ? 'ok' : 'ko'), ' ');
  head.append(kind === 'math' ? el('code', r.top || '∅') : diff(r.segments, r.top));
  head.append(el('span', ` ${pct(r.rate)}`, 'muted'));
  div.append(head);
  if (r.nbest && r.nbest.length > 1) {
    const d = el('details');
    d.append(el('summary', `n-best${r.in_nbest ? ` (✓ #${r.in_nbest})` : ''}`));
    const ol = el('ol');
    for (const c of r.nbest) ol.append(el('li', c.text || '∅'));
    d.append(ol);
    div.append(d);
  }
  const cats = categoryText(r.categories);
  if (cats) div.append(el('div', cats, 'cats'));
  return div;
}

async function loadInk(img, id, sample) {
  try {
    const response = await fetch(`api/ink?id=${encodeURIComponent(id)}&sample=${encodeURIComponent(sample)}`,
      { credentials: 'same-origin', cache: 'no-store', headers: headers() });
    if (!response.ok) throw new Error(response.status);
    const url = URL.createObjectURL(await response.blob());
    blobs.push(url);
    img.src = url;
  } catch {
    img.alt = '⚠';
  }
}

function card(data, s) {
  const div = el('div', null, 'card');
  if (s.route) div.classList.add(`route-${s.route.route}`);
  const top = el('label', null, 'top');
  const box = el('input');
  box.type = 'checkbox';
  box.checked = selected.has(s.id);
  box.addEventListener('change', () => (box.checked ? selected.add(s.id) : selected.delete(s.id)));
  top.append(box, ` ${s.id}`, el('span', ` · ${routeText(s.route)}`, 'route'));
  div.append(top);
  const img = el('img');
  img.alt = `${t('ink')} ${s.id}`;
  img.loading = 'lazy';
  div.append(img);
  loadInk(img, data.meta.id, s.id);
  const info = el('dl');
  const rows = [[t('prompt'), s.prompt]];
  if (s.reference !== s.prompt) rows.push([t('reference'), s.reference]);
  if (s.output_type) rows.push([t('type'), s.output_type]);
  if (s.reading) rows.push([t('stored'), `${s.reading.text ?? '∅'} (${pct(s.reading.cer)})`]);
  if (s.adapted_reading) rows.push([t('adapted'), `${s.adapted_reading.text ?? '∅'} (${pct(s.adapted_reading.cer)})`]);
  if (!s.confirmed) rows.push(['', `${t('confirmed')}: ${t('no')}`]);
  for (const [k, v] of rows) info.append(el('dt', k), el('dd', v));
  div.append(info);
  for (const [tag, r] of Object.entries(s.analysis || {})) div.append(modelBlock(tag, r, data.meta.kind));
  return div;
}

async function capturePage(id, page) {
  revokeBlobs();
  $('detail-error').textContent = '';
  $('detail-title').textContent = id;
  $('grid').replaceChildren();
  if (!current || current.meta.id !== id) selected.clear();
  let data;
  try {
    data = await api(`api/capture?id=${encodeURIComponent(id)}&page=${page}`, { headers: headers() });
  } catch (e) {
    $('detail-error').textContent = e.message;
    $('meta').replaceChildren();
    return;
  }
  current = data;
  dl($('meta'), metaRows(data.meta));
  if (renderAnalysis(data.analysis, data)) startPolling(id);
  // Routing rules and splits.
  const a = data.allowed;
  $('route-rules').textContent = [
    `${t('allowedEval')}: ${a.eval ? t('yes') : `${t('forbidden')} (${a.eval_reason})`}`,
    `${t('allowedTrain')}: ${a.train ? t('yes') : `${t('forbidden')} (${a.train_reason})`}`,
  ].join(' · ');
  const split = $('route-split');
  split.replaceChildren(el('option', t('chooseSplit')));
  split.options[0].value = '';
  for (const s of a.splits) {
    const o = el('option', s);
    o.value = s;
    split.append(o);
  }
  for (const b of document.querySelectorAll('#routing [data-route]')) {
    b.disabled = (b.dataset.route === 'eval' && !a.eval) || (b.dataset.route === 'train' && !a.train);
  }
  $('route-counts').textContent = Object.entries(data.routes).map(([k, v]) => `${k}: ${v}`).join(' · ') || t('noRoute');
  const href = p => `#/capture/${encodeURIComponent(id)}?page=${p}`;
  pager($('sample-pager'), data.page, data.pages, href);
  pager($('sample-pager-bottom'), data.page, data.pages, href);
  const grid = $('grid');
  for (const s of data.samples) grid.append(card(data, s));
}

async function analyse() {
  if (!current) return;
  const id = current.meta.id;
  let confirm = '';
  if (current.reads_test) {
    if (!window.confirm(t('analyseTestWarning'))) return;
    confirm = '&confirm_test=1';
  }
  try {
    await api(`api/analyse?id=${encodeURIComponent(id)}${confirm}`, {
      method: 'POST', headers: headers({ 'X-CSRF-Token': csrf }),
    });
    startPolling(id);
    $('analysis-state').textContent = t('queued');
    $('analyse').disabled = true;
  } catch (e) {
    $('analysis-state').textContent = e.message;
    $('analysis-state').className = 'error';
  }
}

async function decide(routeName) {
  if (!current) return;
  const result = $('route-result');
  result.className = '';
  const all = $('route-scope').value === 'all';
  if (!all && selected.size === 0) {
    result.textContent = t('noSelection');
    return;
  }
  const body = { id: current.meta.id, route: routeName, note: $('route-note').value.trim() };
  if (!all) body.samples = [...selected];
  if (routeName === 'eval') {
    body.split = $('route-split').value;
    if (!body.split) {
      result.textContent = t('needSplit');
      return;
    }
    if (body.split === 'test') {
      if (!window.confirm(t('testWarning'))) return;
      body.confirm_test = true;
    }
  }
  try {
    const r = await api('api/route', {
      method: 'POST', body: JSON.stringify(body),
      headers: headers({ 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }),
    });
    result.textContent = `${t('saved')}: ${r.decision.route}${r.decision.split ? ` · ${r.decision.split}` : ''}, ` +
      `${r.decision.samples.length} ${t('samplesRouted')}`;
    selected.clear();
    $('route-note').value = '';
    const { page } = parseHash();
    await capturePage(current.meta.id, page);
  } catch (e) {
    result.textContent = e.message;
    result.className = 'error';
  }
}

document.addEventListener('DOMContentLoaded', () => {
  translate();
  $('lang').addEventListener('click', () => {
    lang = lang === 'fr' ? 'en' : 'fr';
    sessionStorage.setItem('lang', lang);
    translate();
    route().catch(() => {});
  });
  // The proxy's sign-out link, written by the server when `logout_url` is set,
  // so it shows even before the token is entered.
  const logout = $('logout');
  if (logout.getAttribute('href')) logout.hidden = false;
  logout.addEventListener('click', () => {
    token = '';
    sessionStorage.removeItem('token');
  });
  $('forget').addEventListener('click', () => {
    token = '';
    csrf = '';
    signedIn = false;
    sessionStorage.removeItem('token');
    $('forget').hidden = true;
    $('login').hidden = false;
    $('views').hidden = true;
    show(null);
    $('login-error').textContent = '';
    $('token').focus();
  });
  $('login-form').addEventListener('submit', event => {
    event.preventDefault();
    token = $('token').value.trim();
    $('token').value = '';
    sessionStorage.setItem('token', token);
    session();
  });
  const drop = $('drop');
  drop.addEventListener('dragover', event => { event.preventDefault(); drop.classList.add('over'); });
  drop.addEventListener('dragleave', () => drop.classList.remove('over'));
  drop.addEventListener('drop', event => {
    event.preventDefault();
    drop.classList.remove('over');
    send([...event.dataTransfer.files]);
  });
  $('files').addEventListener('change', event => {
    send([...event.target.files]);
    event.target.value = '';
  });
  $('analyse').addEventListener('click', analyse);
  for (const b of document.querySelectorAll('#routing [data-route]')) {
    b.addEventListener('click', () => decide(b.dataset.route));
  }
  $('select-page').addEventListener('click', () => {
    for (const s of current?.samples || []) selected.add(s.id);
    for (const box of document.querySelectorAll('#grid input[type=checkbox]')) box.checked = true;
  });
  window.addEventListener('hashchange', () => route().catch(() => {}));
  session();
});
