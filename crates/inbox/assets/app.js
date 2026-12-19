// Upload page of inkinbox. No dependency, no build step, no outbound request:
// every URL is relative to the page's <base>, so it works at the root of a
// hostname and under a sub-path.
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
  },
};

let lang = (sessionStorage.getItem('lang') || navigator.language || 'en').startsWith('fr') ? 'fr' : 'en';
let token = sessionStorage.getItem('token') || '';
let csrf = '';
const t = key => strings[lang][key] ?? key;
const $ = id => document.getElementById(id);

function translate() {
  document.documentElement.lang = lang;
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = t(el.dataset.i18n);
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

async function session() {
  try {
    const s = await api('api/session', { headers: headers() });
    csrf = s.csrf;
    $('who').textContent = `${t('signedIn')} ${s.user}`;
    $('login').hidden = true;
    $('upload').hidden = false;
    $('login-error').textContent = '';
    $('forget').hidden = !token;
    if (s.logout_url) {
      $('logout').href = s.logout_url;
      $('logout').hidden = false;
    }
    await recent();
  } catch (e) {
    $('login').hidden = false;
    $('upload').hidden = true;
    $('forget').hidden = true;
    if (token) $('login-error').textContent = `${t('badToken')}: ${e.message}`;
  }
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
    cell(row, e.destination || (e.reasons || []).join('; '));
  }
  const totals = $('totals');
  totals.replaceChildren();
  const groups = data.samples_accepted || {};
  const head = document.createElement('p');
  head.textContent = `${t('totals')} — ${t('zips')}: ${groups.zips?.accepted ?? 0}`;
  totals.append(head);
  for (const group of ['kind', 'uses', 'input']) {
    const span = document.createElement('span');
    span.textContent = `${t(group)}: ` + Object.entries(groups[group] || {}).map(([k, v]) => `${k} ${v}`).join(', ');
    totals.append(span);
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
      folder.textContent = r.destination || '';
    } catch (e) {
      status.textContent = t('rejected');
      status.className = 'rejected';
      reasons.textContent = e.message;
    }
  }
  await recent().catch(() => {});
}

document.addEventListener('DOMContentLoaded', () => {
  translate();
  $('lang').addEventListener('click', () => {
    lang = lang === 'fr' ? 'en' : 'fr';
    sessionStorage.setItem('lang', lang);
    translate();
    if (!$('upload').hidden) recent().catch(() => {});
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
    sessionStorage.removeItem('token');
    $('forget').hidden = true;
    $('login').hidden = false;
    $('upload').hidden = true;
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
  session();
});
