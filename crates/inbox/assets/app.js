// Private page of inkinbox: upload, captures, analysis and routing. No
// dependency, no build step, no outbound request: every URL is relative to
// the page's <base>, so it works at the root of a hostname and under a
// sub-path. Ink comes as JSON from the authenticated ink endpoint, never
// through a path, and is drawn as inline SVG in currentColor so it follows the
// theme. Colours live only in app.css (see tests/theme.rs).
'use strict';

const strings = {
  en: {
    other: 'Français', title: 'InkCommons intake', login: 'Sign in',
    loginHelp: 'Paste the upload token. It stays in this tab only.', token: 'Token', signIn: 'Sign in',
    upload: 'Upload capture ZIPs or InkML files', drop: 'Drop ZIPs or .inkml files here, or', choose: 'choose files', file: 'File',
    status: 'Status', samples: 'Samples', reasons: 'Reasons', destination: 'Folder', recent: 'Recent ingests',
    at: 'Time', kind: 'Kind', uses: 'Uses', input: 'Input', by: 'By',
    privacy: 'Private service. Nothing leaves this machine. Publication of any ink needs a separate explicit go.',
    sender: 'Sender of the e-mail (optional)', senderFrom: 'Sender address', senderReceived: 'Date received',
    senderSubject: 'Subject', senderNotice: 'Notice version',
    pendingZips: 'ZIPs ready to send', sendZips: 'Send ZIPs', sendWithout: 'Send without an address', cancelZips: 'Cancel selection',
    senderHelp: 'Select ZIPs, then check the sender before sending. These details apply to every ZIP listed above and stay in the private consent register. You can add a missing address later on the capture page.',
    addSender: 'Add sender address', saveSender: 'Save address', senderSaved: 'Sender address recorded',
    oneSender: 'Saved only in the private register for this ZIP. Check the address before saving. It cannot be replaced here.',
    sessionSender: 'One address covers all runs in this session ZIP. Check it before saving to the private register. It cannot be replaced here.',
    senderFailed: 'Could not confirm the save. Check the address and reload this capture before trying again.',
    registered: 'sender recorded', notRegistered: 'sender not recorded',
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
    type: 'Type', list: 'List / set', licence: 'Licence', inputMethod: 'Input method', guessed: 'page guessed', correctedOn: 'corrected by the writer on', recordedAs: 'recorded',
    device: 'Device', language: 'Language', guides: 'Guides', pressure: 'Pressure range', counts: 'Counts',
    pointers: 'Pointer types', penAsMouse: 'pen strokes reported as mouse',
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
    diagnosticNote: 'Diagnostic list: dev samples only; test samples are read once, for a final report.',
    byCategory: 'By category', byStep: 'By step', byVocabulary: 'By vocabulary', step: 'step',
    allowedEval: 'Evaluation allowed', allowedTrain: 'Training allowed', forbidden: 'not allowed',
    priorOn: 'LaTeX prior on, weight',
    theme: 'Theme', themeAuto: 'Auto', themeLight: 'Light', themeDark: 'Dark',
    replay: '▶ Replay', pause: '⏸ Pause', replayAll: '▶ Replay all', stopAll: '⏹ Stop', inSequence: 'in sequence',
    speed: 'Speed', realTime: 'real time', compressed: 'compressed', pressureWidth: 'pressure width',
    untimed: 'no time channel: uniform speed', enlarge: '⤢ Enlarge', close: 'Close', restart: '⟲ Restart',
    strokeOrder: 'stroke order', stroke: 'Stroke', start: 'Start', duration: 'Duration', points: 'Points',
    gapBefore: 'Pen up before', spaceHelp: 'Space: play or pause. Escape: close.', inkOf: 'Ink of',
    replayInk: 'replay the ink of',
    expectedText: 'Expected text', prefilled: 'Prefilled from the file’s truth annotation. The demo writes ' +
      'the model’s reading there, not the truth: check and correct it.', noTruth: 'No truth annotation in the file.',
    typeText: 'text', typeNumber: 'numbers', typeFormula: 'formula (LaTeX)', lines: 'Lines',
    singleLine: 'single line', multiLine: 'multi-line', session: 'Session', sessionRun: 'run',
    sessionRemoved: 'removed before export', writer: 'Writer profile', 'other-language': 'another language', writerNotAsked: 'not asked',
    writerSkipped: 'skipped (prefer not to say)', writerLanguage: 'learned to write in', writerLearnedIn: 'learned in',
    writerHand: 'hand', writerCoverage: 'Writer profile coverage', fieldLanguage: 'Language learned in',
    fieldLearnedIn: 'Country learned in', fieldHandedness: 'Writing hand', groupValue: 'Answer', uploads: 'Uploads',
    writers: 'Writers', 'not asked': 'not asked', 'not stated': 'not stated', left: 'left', right: 'right', both: 'both',
    writerCoverageHelp: 'Private counts. A report outside this page merges groups under 5 writers into “other”.',
    myInk: 'it’s my ink (maintainer, private)',
    allowEval: 'evaluation allowed', allowTrain: 'training allowed', ccby: 'CC BY 4.0 licence accepted',
    fileIt: 'File it', filed: 'Filed in', traces: 'traces', nPoints: 'points', timed: 'with time',
    untimedFile: 'no time channel', tooLarge: 'file too large', rawInkml: 'raw InkML (generated manifest)',
    rawDerived: 'raw InkML, manifest derived from CONSENT.md', multilinePending: 'multi-line: segmented into lines at analysis',
    linesFound: 'lines found', linesExpected: 'expected', lineShort: 'L', linesCount: 'lines', notConfirmed: 'no expected text: not analysed',
    'im-finger': 'finger', 'im-stylus-screen': 'stylus on screen', 'im-pen-tablet': 'pen tablet without screen',
    'im-mouse': 'mouse', 'im-trackpad': 'trackpad', 'im-other': 'other',
    latexCode: 'LaTeX code', tokens: 'tokens', notRendered: 'not rendered: shown as code',
    testListBlocked: 'Final test list (math-v1, math-v3, or multi-line test prompts): read once only, for the final report, by the training ' +
      'agent. Never analysed from this page; only the ink and the references are shown.',
    readOnceDevBlocked: 'M8.18d dev list (math-v7): read once only, after training, by the training agent. Never analysed from this ' +
      'page; only the ink and the references are shown.',
    capturedAt: 'Captured', receivedAt: 'Received', decisionAt: 'Decision', analysedAt: 'Analysed',
    reservedTest: 'reserved for the test', assumedUtc: 'stored without offset, read as UTC',
    capturedRun: 'end of the Evaluate run', capturedFile: 'export time in the file name',
    capturedSamples: 'first pen-down to last pen-up of the samples',
    writtenAt: 'Written',
    dates: 'Dates', sortBy: 'Sort by this date',
    lineCol: 'Line', expectedLine: 'Expected', lineBoxes: 'line boxes',
    linesMismatch: 'line counts differ, so each line is shown without a score',
    styleProfiles: 'Style profiles', backStyles: '← Style profiles', writerCol: 'Writer', profileCol: 'Profile',
    styleHelp: 'Private. A profile is computed from samples routed to training only, aligned to their text. It is never published.',
    compute: 'Compute the profile', recompute: 'Recompute', recomputeNeeded: 'Measured with older definitions: recompute needed', download: 'Download (private)', computing: 'Computing…',
    ownInk: 'Maintainer (own ink)', contributor: 'Contributor', notComputed: 'not computed', refused: 'refused',
    styleSummary: 'Input', samplesUsed: 'samples used', leftOut: 'left out', alignmentOutcome: 'alignment',
    savedPrivately: 'saved privately on the server',
    testGeneration: 'Test generation', generate: 'Generate', textLabel: 'Text', seedLabel: 'Seed',
    previewNote: 'Preview only: held in memory, never saved or exported. No text restriction.', previewNoteProtected: 'Preview only: held in memory, never saved or exported. This writer\'s names and signatures are refused (notice 1.2).',
    previewCaption: 'Preview (engine in the writer\'s style)', fallbackLetters: 'School model, no letter template', realCaption: 'A training sample of this writer',
    coherence: 'Coherence', cohOverlap: 'overlapping letter pairs', cohWorst: 'worst', cohXhCv: 'x-height CV',
    cohAscender: 'ascender ratio', cohDescender: 'descender ratio', cohProfile: 'profile',
    cohArches: 'letters with wrong arches', cohReadBack: 'read-back CER', cohLines: 'lines',
    cohTremor: 'stroke tremor', cohConnection: 'connection rate', cohPairs: 'generated/profile per pair',
    layout: 'Page layout (x-heights)', layoutDefault: 'default', lay_line_spacing: 'line spacing', lay_margin_drift: 'margin drift per line',
    lay_margin_sd: 'margin spread', lay_baseline_bow: 'baseline bow', lay_word_offset_sd: 'word baseline spread',
    lay_size_along_line: 'size change along a line', lay_size_down_page: 'size change per line', lay_line_length: 'line length',
    sameText: 'Same text as a training sample', sameTextCaption: 'Training sample', comparison: 'Comparison with the sample',
    cmpMeasure: 'Measure', cmpReal: 'Real', cmpGenerated: 'Generated', cmpUnavailable: 'No comparison',
    cmpDtw: 'Mean letter distance, DTW in x-heights', cmpLetters: 'letters',
    cmp_slant_deg: 'Slant (°)', cmp_ascender_ratio: 'Ascender ratio', cmp_descender_ratio: 'Descender ratio',
    cmp_letter_width: 'Letter width (x-heights)', cmp_word_gap: 'Word gap (x-heights)', cmp_height_cv: 'Letter height CV',
    cmp_connection_rate: 'Connection rate',
    multiscale: 'Multi-scale layout', cmpProfile: 'Profile', cmpDefault: 'default',
    ms_baseline_angle_deg: 'Baseline angle (°)', ms_baseline_sd: 'Baseline wander (x-heights)',
    ms_baseline_bow: 'Baseline curvature (x-heights)', ms_word_gap: 'Word gap (x-heights)',
    ms_word_offset_sd: 'Word baseline spread (x-heights)', ms_size_along_line: 'Size change along a line (per x-height)',
    ms_line_spacing: 'Line spacing (x-heights)', ms_left_margin: 'Left margin (x-heights)',
    ms_margin_drift: 'Margin drift (x-heights per line)', ms_size_down_page: 'x-height drift (per line)',
  },
  fr: {
    other: 'English', title: 'Réception InkCommons', login: 'Connexion',
    loginHelp: 'Collez le jeton d’envoi. Il reste dans cet onglet seulement.', token: 'Jeton', signIn: 'Se connecter',
    upload: 'Envoyer des ZIP de capture ou des fichiers InkML', drop: 'Déposez des ZIP ou des .inkml ici, ou', choose: 'choisissez des fichiers',
    file: 'Fichier', status: 'État', samples: 'Échantillons', reasons: 'Motifs', destination: 'Dossier',
    recent: 'Réceptions récentes', at: 'Heure', kind: 'Type', uses: 'Usages', input: 'Saisie', by: 'Par',
    privacy: 'Service privé. Rien ne quitte cette machine. Toute publication d’encre demande un accord explicite à part.',
    sender: 'Expéditeur du courriel (facultatif)', senderFrom: 'Adresse de l’expéditeur', senderReceived: 'Date de réception',
    senderSubject: 'Objet', senderNotice: 'Version de la notice',
    pendingZips: 'ZIP en attente d’envoi', sendZips: 'Envoyer les ZIP', sendWithout: 'Envoyer sans adresse', cancelZips: 'Annuler la sélection',
    senderHelp: 'Déposez les ZIP, puis vérifiez l’expéditeur avant de les envoyer. Ces informations s’appliquent à tous les ZIP listés et restent dans le registre privé de consentement. Vous pourrez ajouter une adresse manquante sur la fiche de la capture.',
    addSender: 'Ajouter l’adresse de l’expéditeur', saveSender: 'Enregistrer l’adresse', senderSaved: 'Adresse de l’expéditeur enregistrée',
    oneSender: 'L’adresse sera conservée uniquement dans le registre privé pour ce ZIP. Vérifiez-la avant de valider, vous ne pourrez pas la remplacer ici.',
    sessionSender: 'Cette adresse sera associée à toutes les étapes du ZIP de session dans le registre privé. Vérifiez-la avant de valider, vous ne pourrez pas la remplacer ici.',
    senderFailed: 'Enregistrement non confirmé. Vérifiez l’adresse et rechargez la fiche avant de réessayer.',
    registered: 'expéditeur enregistré', notRegistered: 'expéditeur non enregistré',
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
    type: 'Type', list: 'Liste / jeu', licence: 'Licence', inputMethod: 'Mode de saisie', guessed: 'deviné par la page', correctedOn: 'corrigé par la personne le', recordedAs: 'enregistré',
    device: 'Appareil', language: 'Langue', guides: 'Guides', pressure: 'Plage de pression', counts: 'Comptes',
    pointers: 'Types de pointeur', penAsMouse: 'traits de stylet signalés comme souris',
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
    diagnosticNote: 'Liste diagnostique : échantillons dev seulement ; les échantillons test se lisent une fois, pour un rapport final.',
    byCategory: 'Par catégorie', byStep: 'Par étape', byVocabulary: 'Par vocabulaire', step: 'étape',
    allowedEval: 'Évaluation permise', allowedTrain: 'Entraînement permis', forbidden: 'non permis',
    priorOn: 'a priori LaTeX activé, poids',
    theme: 'Thème', themeAuto: 'Auto', themeLight: 'Clair', themeDark: 'Sombre',
    replay: '▶ Rejouer', pause: '⏸ Pause', replayAll: '▶ Tout rejouer', stopAll: '⏹ Arrêter',
    inSequence: 'l’un après l’autre', speed: 'Vitesse', realTime: 'temps réel', compressed: 'compressé',
    pressureWidth: 'épaisseur selon la pression', untimed: 'pas de canal temps : vitesse uniforme',
    enlarge: '⤢ Agrandir', close: 'Fermer', restart: '⟲ Recommencer', strokeOrder: 'ordre des traits',
    stroke: 'Trait', start: 'Début', duration: 'Durée', points: 'Points', gapBefore: 'Levé avant',
    spaceHelp: 'Espace : lecture ou pause. Échap : fermer.', inkOf: 'Encre de',
    replayInk: 'rejouer l’encre de',
    expectedText: 'Texte attendu', prefilled: 'Prérempli depuis l’annotation « truth » du fichier. La démo y écrit ' +
      'la lecture du modèle, pas la vérité : relisez et corrigez.', noTruth: 'Pas d’annotation « truth » dans le fichier.',
    typeText: 'texte', typeNumber: 'nombres', typeFormula: 'formule (LaTeX)', lines: 'Lignes',
    singleLine: 'une ligne', multiLine: 'plusieurs lignes', session: 'Session', sessionRun: 'série',
    sessionRemoved: 'retirés avant l’export', writer: 'Profil du scripteur', 'other-language': 'une autre langue', writerNotAsked: 'non demandé',
    writerSkipped: 'sans réponse (préfère ne pas répondre)', writerLanguage: 'a appris à écrire en', writerLearnedIn: 'appris en/au',
    writerHand: 'main', writerCoverage: 'Couverture du profil des scripteurs', fieldLanguage: 'Langue d’apprentissage',
    fieldLearnedIn: 'Pays d’apprentissage', fieldHandedness: 'Main d’écriture', groupValue: 'Réponse', uploads: 'Envois',
    writers: 'Scripteurs', 'not asked': 'non demandé', 'not stated': 'sans réponse', left: 'gauche', right: 'droite', both: 'les deux',
    writerCoverageHelp: 'Comptes privés. Un rapport hors de cette page fusionne les groupes de moins de 5 scripteurs dans « autre ».',
    myInk: 'c’est mon encre (mainteneur, privée)',
    allowEval: 'évaluation permise', allowTrain: 'entraînement permis', ccby: 'licence CC BY 4.0 acceptée',
    fileIt: 'Classer', filed: 'Classé dans', traces: 'traits', nPoints: 'points', timed: 'avec le temps',
    untimedFile: 'pas de canal temps', tooLarge: 'fichier trop gros', rawInkml: 'InkML brut (manifeste généré)',
    rawDerived: 'InkML brut, manifeste déduit de CONSENT.md', multilinePending: 'multiligne : segmentée en lignes à l’analyse',
    linesFound: 'lignes trouvées', linesExpected: 'attendues', lineShort: 'L', linesCount: 'lignes', notConfirmed: 'pas de texte attendu : non analysé',
    'im-finger': 'doigt', 'im-stylus-screen': 'stylet sur écran', 'im-pen-tablet': 'tablette graphique sans écran',
    'im-mouse': 'souris', 'im-trackpad': 'pavé tactile', 'im-other': 'autre',
    latexCode: 'Code LaTeX', tokens: 'jetons', notRendered: 'non rendue : affichée en code',
    testListBlocked: 'Liste de test finale (math-v1, math-v3, ou consignes multi-lignes de test) : lue une seule fois, pour le rapport final, par ' +
      'l’agent d’entraînement. Jamais analysée depuis cette page ; seules l’encre et les références s’affichent.',
    readOnceDevBlocked: 'Liste dev de M8.18d (math-v7) : lue une seule fois, après l’entraînement, par l’agent d’entraînement. ' +
      'Jamais analysée depuis cette page ; seules l’encre et les références s’affichent.',
    capturedAt: 'Capturé le', receivedAt: 'Reçu le', decisionAt: 'Décision', analysedAt: 'Analysé le',
    reservedTest: 'réservé au test', assumedUtc: 'stocké sans décalage horaire, lu comme UTC',
    capturedRun: 'fin de la session Évaluer', capturedFile: 'heure d’export dans le nom du fichier',
    capturedSamples: 'du premier posé au dernier levé de stylo des échantillons',
    writtenAt: 'Écrit le',
    dates: 'Dates', sortBy: 'Trier sur cette date',
    lineCol: 'Ligne', expectedLine: 'Attendu', lineBoxes: 'cadres de lignes',
    linesMismatch: 'nombres de lignes différents : chaque ligne est montrée sans score',
    styleProfiles: 'Profils de style', backStyles: '← Profils de style', writerCol: 'Scripteur', profileCol: 'Profil',
    styleHelp: 'Privé. Un profil est calculé à partir des seuls échantillons orientés vers l’entraînement, alignés sur leur texte. Il n’est jamais publié.',
    compute: 'Calculer le profil', recompute: 'Recalculer', recomputeNeeded: 'Mesuré avec des définitions antérieures : recalcul nécessaire', download: 'Télécharger (privé)', computing: 'Calcul…',
    ownInk: 'Mainteneur (encre personnelle)', contributor: 'Contributeur', notComputed: 'non calculé', refused: 'refusé',
    styleSummary: 'Entrées', samplesUsed: 'échantillons utilisés', leftOut: 'écartés', alignmentOutcome: 'alignement',
    savedPrivately: 'enregistré en privé sur le serveur',
    testGeneration: 'Génération de test', generate: 'Générer', textLabel: 'Texte', seedLabel: 'Graine',
    previewNote: 'Aperçu seulement : gardé en mémoire, jamais enregistré ni exporté. Aucune restriction de texte.', previewNoteProtected: 'Aperçu seulement : gardé en mémoire, jamais enregistré ni exporté. Noms et signatures de ce scripteur refusés (notice 1.2).',
    previewCaption: 'Aperçu (moteur dans le style du scripteur)', fallbackLetters: 'Modèle scolaire, sans gabarit de lettre', realCaption: 'Un échantillon d’entraînement de ce scripteur',
    coherence: 'Cohérence', cohOverlap: 'paires de lettres qui se chevauchent', cohWorst: 'pire', cohXhCv: 'CV de la hauteur d’x',
    cohAscender: 'rapport des hampes', cohDescender: 'rapport des jambages', cohProfile: 'profil',
    cohArches: 'lettres aux arches fausses', cohReadBack: 'CER de relecture', cohLines: 'lignes',
    cohTremor: 'tremblement du tracé', cohConnection: 'taux de liaison', cohPairs: 'généré/profil par paire',
    layout: 'Mise en page (hauteurs d’x)', layoutDefault: 'par défaut', lay_line_spacing: 'interligne', lay_margin_drift: 'dérive de la marge par ligne',
    lay_margin_sd: 'dispersion de la marge', lay_baseline_bow: 'courbure de la ligne de base', lay_word_offset_sd: 'dispersion des lignes de base des mots',
    lay_size_along_line: 'variation de taille le long d’une ligne', lay_size_down_page: 'variation de taille par ligne', lay_line_length: 'longueur de ligne',
    sameText: 'Même texte qu’un échantillon d’entraînement', sameTextCaption: 'Échantillon d’entraînement', comparison: 'Comparaison avec l’échantillon',
    cmpMeasure: 'Mesure', cmpReal: 'Réel', cmpGenerated: 'Généré', cmpUnavailable: 'Pas de comparaison',
    cmpDtw: 'Distance moyenne par lettre, DTW en hauteurs d’x', cmpLetters: 'lettres',
    cmp_slant_deg: 'Inclinaison (°)', cmp_ascender_ratio: 'Rapport des hampes', cmp_descender_ratio: 'Rapport des jambages',
    cmp_letter_width: 'Largeur de lettre (hauteurs d’x)', cmp_word_gap: 'Espace entre mots (hauteurs d’x)', cmp_height_cv: 'CV de la hauteur des lettres',
    cmp_connection_rate: 'Taux de liaison',
    multiscale: 'Mise en page multi-échelle', cmpProfile: 'Profil', cmpDefault: 'par défaut',
    ms_baseline_angle_deg: 'Angle de la ligne de base (°)', ms_baseline_sd: 'Ondulation de la ligne de base (hauteurs d’x)',
    ms_baseline_bow: 'Courbure de la ligne de base (hauteurs d’x)', ms_word_gap: 'Espace entre mots (hauteurs d’x)',
    ms_word_offset_sd: 'Dispersion des lignes de base des mots (hauteurs d’x)', ms_size_along_line: 'Variation de taille le long d’une ligne (par hauteur d’x)',
    ms_line_spacing: 'Interligne (hauteurs d’x)', ms_left_margin: 'Marge gauche (hauteurs d’x)',
    ms_margin_drift: 'Dérive de la marge (hauteurs d’x par ligne)', ms_size_down_page: 'Dérive de la hauteur d’x (par ligne)',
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
let poll = null;
let current = null; // the capture page shown
const selected = new Set();
const t = key => strings[lang][key] ?? key;
const cat = key => categories[lang][key] ?? key;
const $ = id => document.getElementById(id);
// `m8.17b-math-preview+prior-0.25` is the maths model with the M8.11c LaTeX prior on.
const modelName = tag => {
  const m = /^(.*)\+prior-([0-9.]+)$/.exec(tag);
  return m ? `${m[1]} + ${t('priorOn')} ${m[2]}` : tag;
};
const pct = x => (typeof x === 'number' ? `${(100 * x).toFixed(2)} %` : '');

// ---------------------------------------------------------------------------
// Theme: Auto follows prefers-color-scheme live; Light and Dark force it. The
// choice is kept in localStorage and applied as <html data-theme>. This runs
// in <head>, before the body is drawn, so there is no flash.

const darkQuery = matchMedia('(prefers-color-scheme: dark)');
const themeChoice = () => {
  const v = localStorage.getItem('theme');
  return v === 'light' || v === 'dark' ? v : 'auto';
};
function applyTheme() {
  const choice = themeChoice();
  document.documentElement.dataset.theme = choice === 'auto' ? (darkQuery.matches ? 'dark' : 'light') : choice;
}
applyTheme();
darkQuery.addEventListener('change', applyTheme);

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
  if (view !== 'detail') resetSender();
  for (const id of ['upload', 'list', 'detail', 'styles', 'style', 'population']) $(id).hidden = id !== view;
}

async function session() {
  try {
    const s = await api('api/session', { headers: headers() });
    csrf = s.csrf;
    if (s.notice && !$('sender-notice').value) $('sender-notice').value = s.notice;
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
  return {
    path, page: Math.max(1, parseInt(params.get('page') || '1', 10) || 1),
    sort: params.get('sort') || 'received', order: params.get('order') === 'asc' ? 'asc' : 'desc',
  };
}

async function route() {
  if (!signedIn) return;
  stopPolling();
  const { path, page, sort, order } = parseHash();
  if (path === '/captures') {
    show('list');
    await captureList(page, sort, order).catch(e => { $('list-pager').textContent = e.message; });
  } else if (path.startsWith('/capture/')) {
    show('detail');
    await capturePage(decodeURIComponent(path.slice('/capture/'.length)), page);
  } else if (path === '/styles') {
    show('styles');
    await styleList().catch(e => { $('styles-error').textContent = e.message; });
  } else if (path === '/population') {
    show('population');
    await populationPage(new URLSearchParams(location.hash.split('?')[1] || ''));
  } else if (path.startsWith('/style/')) {
    show('style');
    await stylePage(decodeURIComponent(path.slice('/style/'.length)));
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
// Style profiles (ADR 0043): private, one writer at a time. The page draws the
// stored profile; nothing here is published.

let styleWriter = null;
let styleProfile = null;
// Writers measured under notice 1.2: their names and signatures are refused.
const styleProtected = new Set();
let styleWritersSeen = false;

function writerName(w) {
  return w.own ? t('ownInk') : `${t('contributor')} ${w.id}`;
}

async function styleList() {
  $('styles-error').textContent = '';
  const data = await api('api/style/writers', { headers: headers() });
  const body = $('style-list').tBodies[0];
  body.replaceChildren();
  styleProtected.clear();
  styleWritersSeen = true;
  for (const w of data.writers) {
    if (w.protected) styleProtected.add(w.id);
    const row = body.insertRow();
    const name = cell(row, '');
    if (w.refusal) {
      name.textContent = writerName(w);
    } else {
      const a = el('a', writerName(w));
      a.href = `#/style/${encodeURIComponent(w.id)}`;
      name.append(a);
    }
    cell(row, w.own ? '' : w.captures);
    populationPicker(row, w);
    if (w.refusal) cell(row, `${t('refused')}: ${w.refusal}`, 'muted');
    else if (w.profile && w.profile.current === false) cell(row, `${w.profile.created} · ${t('recomputeNeeded')}`, 'muted');
    else if (w.profile) cell(row, `${w.profile.created} · ${w.profile.samples} ${t('samplesUsed')} · ${t('alignmentOutcome')} ${w.profile.alignment}`);
    else cell(row, t('notComputed'), 'muted');
  }
}

async function stylePage(id) {
  styleWriter = id;
  styleProfile = null;
  $('style-title').textContent = id === 'own' ? t('ownInk') : `${t('contributor')} ${id}`;
  $('style-error').textContent = '';
  $('style-state').textContent = '';
  $('style-body').replaceChildren();
  $('style-download').hidden = true;
  $('style-generate').hidden = true;
  $('style-preview').replaceChildren();
  $('style-compute').textContent = t('compute');
  if (!styleWritersSeen) {
    const data = await api('api/style/writers', { headers: headers() }).catch(() => ({ writers: [] }));
    for (const w of data.writers) if (w.protected) styleProtected.add(w.id);
    styleWritersSeen = true;
  }
  const note = document.querySelector('#style-generate [data-i18n^="previewNote"]');
  if (note) {
    note.dataset.i18n = styleProtected.has(id) ? 'previewNoteProtected' : 'previewNote';
    note.textContent = t(note.dataset.i18n);
  }
  try {
    styleProfile = await api(`api/style/profile?writer=${encodeURIComponent(id)}`, { headers: headers() });
    drawStats($('style-body'), styleProfile);
    $('style-download').hidden = false;
    $('style-generate').hidden = false;
    $('style-compute').textContent = t('recompute');
    if (styleProfile.definitions_current === false) $('style-state').textContent = t('recomputeNeeded');
    // Default view: the first training sample next to its text generated.
    styleSample = 0;
    if ($('style-generate').open) styleSameText();
  } catch (e) {
    $('style-state').textContent = e.message;
  }
}

async function styleCompute() {
  if (!styleWriter) return;
  $('style-compute').disabled = true;
  $('style-error').textContent = '';
  $('style-state').textContent = t('computing');
  try {
    const r = await api(`api/style/compute?writer=${encodeURIComponent(styleWriter)}`, {
      method: 'POST', headers: headers({ 'X-CSRF-Token': csrf }),
    });
    await stylePage(styleWriter);
    const a = Object.entries(r.summary.alignment || {}).map(([k, v]) => `${k} ${v}`).join(', ');
    $('style-state').textContent = `${t('savedPrivately')} · ${t('alignmentOutcome')}: ${a || '–'}` +
      (r.summary.alignment_unavailable ? ` · ${r.summary.alignment_unavailable}` : '');
  } catch (e) {
    $('style-error').textContent = e.message;
    $('style-state').textContent = '';
  } finally {
    $('style-compute').disabled = false;
  }
}

// Static drawing of the page's ink JSON, in currentColor.
function staticInk(json, height = 120) {
  const [x, y, w, h] = json.viewBox || [0, 0, 1, 1];
  const svg = svgEl('svg', {
    viewBox: `${x} ${y} ${w} ${h}`, height, width: Math.round(height * w / Math.max(h, 1e-6)), role: 'img',
  });
  const width = Math.max(w, h) / 250;
  for (const s of json.strokes || []) {
    if (!s.length) continue;
    svg.append(svgEl('polyline', {
      points: s.map(p => `${p[0]},${p[1]}`).join(' '), fill: 'none', stroke: 'currentColor',
      'stroke-width': width, 'stroke-linecap': 'round', 'stroke-linejoin': 'round',
    }));
  }
  return svg;
}

// Previews and real samples at one fixed scale: an x-height of this many
// pixels, so generated and real ink read at the same size. The figure grows
// downwards with the text, it never shrinks it to fit.
const PREVIEW_XH_PX = 22;
// Mean advance of the engine per character, in x-heights (synthetic prose).
const ENGINE_ADVANCE_XH = 1.45;

function scaledInk(json) {
  const [x, y, w, h] = json.viewBox || [0, 0, 1, 1];
  const xh = num(json.x_height) || Math.max(h, 1e-6) / 3;
  const k = PREVIEW_XH_PX / xh;
  const svg = svgEl('svg', {
    viewBox: `${x} ${y} ${w} ${h}`, width: Math.max(1, Math.round(w * k)), height: Math.max(1, Math.round(h * k)), role: 'img',
  });
  const width = num(json.width) || Math.max(w, h) / 250;
  for (const s of json.strokes || []) {
    if (!s.length) continue;
    svg.append(svgEl('polyline', {
      points: s.map(p => `${p[0]},${p[1]}`).join(' '), fill: 'none', stroke: 'currentColor',
      'stroke-width': width, 'stroke-linecap': 'round', 'stroke-linejoin': 'round',
    }));
  }
  return svg;
}

// Characters per line that fit the preview box at the fixed scale.
function previewLineWidth() {
  const box = $('style-preview').clientWidth || 600;
  return Math.max(10, Math.floor((box - 24) / (PREVIEW_XH_PX * ENGINE_ADVANCE_XH)));
}

// One line of coherence measures of a preview (graphometry `coherence`).
function coherenceText(c) {
  if (!c) return '';
  const shown = (v) => (v === null || v === undefined ? '–' : String(v));
  const ratio = (r) => `${shown(r.generated)} (${t('cohProfile')} ${shown(r.profile)})`;
  const parts = [
    `${t('cohOverlap')} ${c.overlap.piled}/${c.overlap.pairs}, ${t('cohWorst')} ${shown(c.overlap.worst)}`,
    `${t('cohXhCv')} ${shown(c.x_height_cv)}`,
    `${t('cohAscender')} ${ratio(c.ascender_ratio)}`,
    `${t('cohDescender')} ${ratio(c.descender_ratio)}`,
    `${t('cohArches')} ${c.arches.mismatched}/${c.arches.letters}`,
  ];
  if (c.tremor) parts.push(`${t('cohTremor')} ${ratio(c.tremor)}`);
  if (c.connection) {
    const pairs = (c.connection.pairs || [])
      .map((p) => `${p.pair} ${shown(p.generated)}/${shown(p.profile)}`).join(', ');
    parts.push(`${t('cohConnection')} ${ratio(c.connection)}${pairs ? ` (${t('cohPairs')}: ${pairs})` : ''}`);
  }
  if (c.read_back) parts.push(`${t('cohReadBack')} ${shown(c.read_back.cer)} (${c.read_back.model}, ${c.read_back.lines} ${t('cohLines')})`);
  return `${t('coherence')}: ${parts.join(' · ')}`;
}

// One line of the page layout used, each value not measured in the profile
// labelled as a default.
function layoutText(layout) {
  if (!layout) return '';
  const parts = Object.entries(layout)
    .filter(([, v]) => v.value !== null && v.value !== undefined)
    .map(([k, v]) => `${t(`lay_${k}`)} ${v.value}${v.default ? ` (${t('layoutDefault')})` : ''}`);
  return parts.length ? `${t('layout')}: ${parts.join(' · ')}` : '';
}

// The generated figure: ink, caption (fallback letters, fitted parameters),
// the page layout and the coherence line.
function previewFigure(preview) {
  const fig = el('figure');
  const fitted = Object.entries(preview.fitted || {}).map(([k, v]) => `${k} ${v}`).join(', ');
  const fallback = preview.fallback || [];
  const legend = fallback.length ? ` · ${t('fallbackLetters')} (${fallback.length}): ${fallback.join(' ')}` : '';
  fig.append(scaledInk(preview.ink), el('figcaption', `${t('previewCaption')}${legend} · ${fitted}`));
  const layout = layoutText(preview.layout);
  if (layout) fig.append(el('p', layout));
  const coherence = coherenceText(preview.coherence);
  if (coherence) fig.append(el('p', coherence));
  return fig;
}

// A real sample's ink, at the preview's scale.
async function realFigure(real, caption) {
  const ink = await api(
    `api/ink?id=${encodeURIComponent(real.capture)}&sample=${encodeURIComponent(real.sample)}&format=json`,
    { headers: headers() },
  );
  const fig = el('figure');
  fig.append(scaledInk(ink), el('figcaption', caption));
  return fig;
}

async function styleGenerate(event) {
  event.preventDefault();
  if (!styleWriter) return;
  const out = $('style-preview');
  out.replaceChildren();
  $('style-generate-error').textContent = '';
  try {
    const r = await api('api/style/generate', {
      method: 'POST',
      headers: headers({ 'X-CSRF-Token': csrf, 'Content-Type': 'application/json' }),
      body: JSON.stringify({
        writer: styleWriter, text: $('style-text').value, seed: parseInt($('style-seed').value, 10) || 1,
        width: previewLineWidth(),
      }),
    });
    out.append(previewFigure(r.preview));
    if (r.real) out.append(await realFigure(r.real, t('realCaption')));
  } catch (e) {
    $('style-generate-error').textContent = e.message;
  }
}

// Next training sample shown by "same text"; reset for every writer.
let styleSample = 0;

// The comparison of a real sample with its text generated: mean letter
// distance and the line measures of both.
function comparisonTable(c) {
  if (!c) return null;
  const box = el('div');
  if (c.unavailable) box.append(el('p', `${t('cmpUnavailable')}: ${c.unavailable}`, 'muted'));
  else box.append(letterTable(c));
  const ms = multiscaleTable(c.multiscale);
  if (ms) box.append(el('h4', t('multiscale')), ms);
  return box;
}

// Line and page measures of the sample and of its generated page, with the
// value the generator was given; a value the profile does not measure is
// labelled as a default.
function multiscaleTable(rows) {
  if (!rows || !rows.length) return null;
  const table = el('table', null, 'stats');
  const head = table.createTHead().insertRow();
  for (const h of [t('cmpMeasure'), t('cmpReal'), t('cmpGenerated'), t('cmpProfile')]) head.append(el('th', h));
  const body = table.createTBody();
  const shown = (v) => (v === null || v === undefined ? '–' : String(v));
  for (const r of rows) {
    const tr = body.insertRow();
    cell(tr, t(`ms_${r.name}`));
    cell(tr, shown(r.real));
    cell(tr, shown(r.generated));
    cell(tr, r.default ? `${shown(r.profile)} (${t('cmpDefault')})` : shown(r.profile), r.default ? 'muted' : undefined);
  }
  return table;
}

// The letter comparison of a one-line sample.
function letterTable(c) {
  const table = el('table', null, 'stats');
  const head = table.createTHead().insertRow();
  for (const h of [t('cmpMeasure'), t('cmpReal'), t('cmpGenerated')]) head.append(el('th', h));
  const body = table.createTBody();
  const row = (name, real, generated) => {
    const tr = body.insertRow();
    cell(tr, name);
    cell(tr, real === null || real === undefined ? '–' : String(real));
    cell(tr, generated === null || generated === undefined ? '–' : String(generated));
  };
  row(`${t('cmpDtw')} (${c.letters} ${t('cmpLetters')})`, '', c.dtw);
  for (const m of c.measures || []) row(t(`cmp_${m.name}`), m.real, m.generated);
  return table;
}

// One of the writer's training samples, next to its text generated in the
// writer's style at the same scale, with their comparison.
async function styleSameText() {
  if (!styleWriter) return;
  const out = $('style-preview');
  out.replaceChildren();
  $('style-generate-error').textContent = '';
  try {
    const r = await api('api/style/generate', {
      method: 'POST',
      headers: headers({ 'X-CSRF-Token': csrf, 'Content-Type': 'application/json' }),
      body: JSON.stringify({
        writer: styleWriter, same_text: true, sample: styleSample,
        seed: parseInt($('style-seed').value, 10) || 1,
      }),
    });
    styleSample = r.real.index + 1;
    out.append(await realFigure(r.real, `${t('sameTextCaption')} ${r.real.index + 1}/${r.real.count}`));
    out.append(previewFigure(r.preview));
    const table = comparisonTable(r.preview.comparison);
    if (table) {
      const fig = el('figure');
      fig.append(el('figcaption', t('comparison')), table);
      out.append(fig);
    }
  } catch (e) {
    $('style-generate-error').textContent = e.message;
  }
}

// A local file from the profile already shown: no second request, no link
// that could be shared.
function styleDownload() {
  if (!styleProfile || !styleWriter) return;
  const blob = new Blob([JSON.stringify(styleProfile, null, 2)], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = el('a');
  a.href = url;
  a.download = `style-profile-${styleWriter}.json`;
  document.body.append(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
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
    cell(row, '', 'date').append(timeNode(e.at ? { at: e.at } : null) ?? dash());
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
  await writerTables().catch(() => {});
}

// ---------------------------------------------------------------------------
// Raw InkML files: check each on the server, then a form per file.

const MAX_INKML = 4 * 1024 * 1024;
const INPUT_METHODS = ['finger', 'stylus-screen', 'pen-tablet', 'mouse', 'trackpad', 'other'];

function choice(name, options, value) {
  const select = el('select');
  select.name = name;
  for (const [v, label] of options) {
    const o = el('option', label);
    o.value = v;
    select.append(o);
  }
  select.value = value;
  return select;
}

function labelled(text, control) {
  const label = el('label', `${text} `);
  label.append(control);
  return label;
}

async function rawForm(file) {
  const box = el('form', null, 'raw-form');
  box.append(el('h3', file.name));
  $('raw-forms').append(box);
  const status = el('p', null, '');
  status.setAttribute('role', 'status');
  if (file.size > MAX_INKML) {
    status.textContent = `${t('tooLarge')} (> 4 MiB)`;
    status.className = 'error';
    box.append(status);
    return;
  }
  const inkml = await file.text();
  let info;
  try {
    info = await api('api/inkml/check', {
      method: 'POST', body: JSON.stringify({ name: file.name, inkml }),
      headers: headers({ 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }),
    });
  } catch (e) {
    status.textContent = `${t('rejected')}: ${e.message}`;
    status.className = 'error';
    box.append(status);
    return;
  }
  box.append(el('p', `${info.traces} ${t('traces')}, ${info.points} ${t('nPoints')}, ` +
    `${info.timed ? t('timed') : t('untimedFile')}`, 'muted'));
  const text = el('textarea');
  text.rows = Math.min(8, Math.max(2, (info.truth || '').split('\n').length + 1));
  text.value = info.truth || '';
  text.required = true;
  const textLabel = el('label', null, 'block');
  textLabel.append(el('span', t('expectedText')), text);
  box.append(textLabel, el('p', info.truth ? t('prefilled') : t('noTruth'), 'muted'));
  const type = choice('type', [['text', t('typeText')], ['number', t('typeNumber')], ['formula', t('typeFormula')]], 'text');
  const lines = choice('lines', [['single', t('singleLine')], ['multi', t('multiLine')]],
    (info.lines || 1) > 1 ? 'multi' : 'single');
  text.addEventListener('input', () => { if (text.value.trim().includes('\n')) lines.value = 'multi'; });
  const language = choice('language', [['fr', 'fr'], ['en', 'en'], ['und', 'und']],
    ['fr', 'en'].includes(info.language) ? info.language : lang);
  // Default from the file: pen-tablet when most strokes have a pen's varying pressure.
  const input = choice('input', INPUT_METHODS.map(m => [m, t(`im-${m}`)]),
    INPUT_METHODS.includes(info.input) ? info.input : 'stylus-screen');
  const row = el('p', null, 'raw-fields');
  row.append(labelled(t('type'), type), labelled(t('lines'), lines), labelled(t('language'), language),
    labelled(t('inputMethod'), input));
  box.append(row);
  const check = (key, checked) => {
    const c = el('input');
    c.type = 'checkbox';
    c.checked = checked;
    const l = el('label');
    l.append(c, ` ${t(key)}`);
    return [c, l];
  };
  const [own, ownLabel] = check('myInk', true);
  const [evaluation, evalLabel] = check('allowEval', true);
  const [training, trainLabel] = check('allowTrain', false);
  const [licence, licenceLabel] = check('ccby', false);
  const uses = el('span', null, 'raw-uses');
  uses.append(evalLabel, ' ', trainLabel, ' ', licenceLabel);
  uses.hidden = true;
  own.addEventListener('change', () => { uses.hidden = own.checked; });
  training.addEventListener('change', () => { if (training.checked) evaluation.checked = true; });
  evaluation.addEventListener('change', () => { if (!evaluation.checked) training.checked = false; });
  const owner = el('p');
  owner.append(ownLabel, ' ', uses);
  const submit = el('button', t('fileIt'));
  submit.type = 'submit';
  box.append(owner, submit, ' ', status);
  box.addEventListener('submit', async event => {
    event.preventDefault();
    submit.disabled = true;
    status.className = '';
    status.textContent = t('sending');
    const form = {
      text: text.value, type: type.value, lines: lines.value, language: language.value, input: input.value,
      own: own.checked,
    };
    if (!own.checked) Object.assign(form, { evaluation: evaluation.checked, training: training.checked, licence: licence.checked });
    try {
      const r = await api('api/inkml', {
        method: 'POST', body: JSON.stringify({ name: file.name, inkml, form }),
        headers: headers({ 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }),
      });
      status.replaceChildren(`${t('filed')} `, folderLink(r.destination));
      status.className = 'accepted';
      for (const c of box.querySelectorAll('input, select, textarea')) c.disabled = true;
      await recent().catch(() => {});
    } catch (e) {
      status.textContent = `${t('rejected')}: ${e.message}`;
      status.className = 'error';
      submit.disabled = false;
    }
  });
}

// The sender of the e-mail, when given, goes to the private consent register
// in a JSON body (never in a URL), linked to the ZIP's SHA-256.
async function register(sha256, sender, note) {
  const body = { sha256, ...sender };
  if (!body.from && !body.received && !body.subject) return;
  try {
    await api('api/consent', {
      method: 'POST', body: JSON.stringify(body),
      headers: headers({ 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }),
    });
    if (sender.from) note.append(note.textContent ? '; ' : '', t('registered'));
    return true;
  } catch {
    note.append(note.textContent ? '; ' : '', t('notRegistered'));
    note.className = 'error';
  }
}

// Only confirmation sends a ZIP. Raw InkML keeps its own review form.
let pendingZips = [];

function displayBatch() {
  $('pending-zips').replaceChildren(...pendingZips.map(f => el('li', f.name)));
  $('pending-title').hidden = $('pending-zips').hidden = $('batch-actions').hidden = !pendingZips.length;
  updateSendLabel();
}

function updateSendLabel() {
  $('submit-zips').textContent = t($('sender-from').value.trim() ? 'sendZips' : 'sendWithout');
}

function clearBatch() {
  pendingZips = [];
  $('sender-from').value = $('sender-received').value = $('sender-subject').value = '';
  displayBatch();
}

async function stageFiles(files) {
  const inkml = files.filter(f => f.name.toLowerCase().endsWith('.inkml'));
  pendingZips.push(...files.filter(f => !inkml.includes(f)));
  displayBatch();
  for (const f of inkml) await rawForm(f);
}

async function submitBatch(event) {
  event.preventDefault();
  if (!signedIn || !pendingZips.length || $('submit-zips').disabled) return;
  const files = pendingZips;
  const sender = {
    from: $('sender-from').value.trim(), received: $('sender-received').value,
    subject: $('sender-subject').value.trim(), notice: $('sender-notice').value.trim(),
  };
  // Snapshot once. The next selection may belong to another writer.
  clearBatch();
  $('submit-zips').disabled = true;
  try {
    await send(files, sender, csrf);
  } finally {
    $('submit-zips').disabled = false;
  }
}

async function send(files, sender, sessionCsrf) {
  const table = $('results');
  table.hidden = false;
  for (const file of files) {
    if (!signedIn || sessionCsrf !== csrf) return;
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
      if (r.status === 'session') {
        // A session ZIP: each run filed as its own capture, with its status.
        reasons.textContent = r.runs.map(x => `${x.run} ${x.kind}: ${t(x.status)}`).join('; ');
        for (const x of r.runs) folder.append(folderLink(x.destination), ' ');
      } else folder.append(folderLink(r.destination));
      if (!signedIn || sessionCsrf !== csrf) return;
      if (r.status !== 'rejected' && r.sha256) {
        const saved = await register(r.sha256, sender, reasons);
        const capture = folder.querySelector('a');
        if (capture && (!saved || !sender.from)) {
          const link = el('a', t('addSender'));
          link.href = capture.href;
          reasons.append(reasons.textContent ? ' ' : '', link);
        }
      }
    } catch (e) {
      status.textContent = t('rejected');
      status.className = 'rejected';
      reasons.textContent = e.message;
    }
  }
  await recent().catch(() => {});
}

// ---------------------------------------------------------------------------
// Dates. The server sends UTC (`…Z`); the page shows the browser's local
// time with an absolute date, and keeps the UTC value in <time datetime>
// and the title. Unknown dates show "—", never a guess.

const DASH = '—';
const dateFormat = () => new Intl.DateTimeFormat(lang === 'fr' ? 'fr-FR' : 'en-GB',
  { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
const dayFormat = () => new Intl.DateTimeFormat('en-CA', { year: 'numeric', month: '2-digit', day: '2-digit' });

// A <time> for {at, assumed_utc}, or null when the value is missing or unreadable.
function timeNode(v, note) {
  const d = v?.at ? new Date(v.at) : null;
  if (!d || Number.isNaN(d.getTime())) return null;
  const e = el('time', dateFormat().format(d));
  e.dateTime = v.at;
  e.title = [v.at, v.assumed_utc ? t('assumedUtc') : null, note].filter(Boolean).join(' — ');
  return e;
}

function dash() {
  return el('span', DASH, 'muted');
}

// Writing time: one date, or a range when first and last fall on different local days.
function capturedNode(c) {
  const note = c ? t({ run: 'capturedRun', samples: 'capturedSamples' }[c.basis] ?? 'capturedFile') : null;
  const last = timeNode(c?.last, note);
  if (!last) return dash();
  const first = timeNode(c.first, note);
  if (!first || dayFormat().format(new Date(c.first.at)) === dayFormat().format(new Date(c.last.at))) return last;
  const span = el('span');
  span.append(first, ' – ', last);
  return span;
}

function decisionNode(d) {
  const at = timeNode(d);
  if (!at) return dash();
  const span = el('span', `${d.route}${d.split ? ` (${d.split})` : ''} · `);
  span.append(at);
  return span;
}

function analysedNode(a) {
  if (a?.reserved === 'test') return el('span', t('reservedTest'), 'blocked');
  return timeNode(a) ?? dash();
}

const DATE_COLUMNS = [
  ['captured', 'capturedAt', d => capturedNode(d?.captured)],
  ['received', 'receivedAt', d => timeNode(d?.received) ?? dash()],
  ['decision', 'decisionAt', d => decisionNode(d?.decision)],
  ['analysed', 'analysedAt', d => analysedNode(d?.analysed)],
];


// A short duration: ms under a second, then seconds, then minutes.
function duration(secs) {
  if (secs < 1) return `${Math.round(secs * 1000)} ms`;
  if (secs < 60) return `${secs.toFixed(1)} s`;
  return `${Math.floor(secs / 60)} min ${Math.round(secs % 60)} s`;
}

// A sample's own writing time (`started_at` → `ended_at`, UTC): local start
// with seconds, the end's time (with its date only on another local day)
// and the duration. Null when the sample records no times.
function sampleTimeNode(s) {
  const a = s?.started_at ? new Date(s.started_at) : null;
  const b = s?.ended_at ? new Date(s.ended_at) : null;
  if (!a || !b || Number.isNaN(a.getTime()) || Number.isNaN(b.getTime())) return null;
  const locale = lang === 'fr' ? 'fr-FR' : 'en-GB';
  const full = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short', year: 'numeric',
    hour: '2-digit', minute: '2-digit', second: '2-digit' });
  const clock = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' });
  const sameDay = dayFormat().format(a) === dayFormat().format(b);
  const stamp = (d, iso, fmt) => {
    const e = el('time', fmt.format(d));
    e.dateTime = iso;
    e.title = iso;
    return e;
  };
  const span = el('span', null, 'written');
  const secs = Math.max(0, (b - a) / 1000);
  span.append(stamp(a, s.started_at, full), ' → ', stamp(b, s.ended_at, sameDay ? clock : full),
    el('span', ` (${duration(secs)})`, 'muted'));
  return span;
}
function dateRows(dates) {
  return DATE_COLUMNS.map(([, label, node]) => [label, node(dates)]);
}

// ---------------------------------------------------------------------------
// Captures list.

async function captureList(page, sort = 'received', order = 'desc') {
  const data = await api(`api/captures?page=${page}&sort=${encodeURIComponent(sort)}&order=${encodeURIComponent(order)}`,
    { headers: headers() });
  const listHref = (s, o, p) => `#/captures?sort=${s}&order=${o}&page=${p}`;
  for (const th of $('capture-list').querySelectorAll('th[data-sort]')) {
    const key = th.dataset.sort;
    const active = key === data.sort;
    th.setAttribute('aria-sort', active ? (data.order === 'asc' ? 'ascending' : 'descending') : 'none');
    const a = el('a', `${t(th.dataset.i18n)}${active ? (data.order === 'asc' ? ' ▲' : ' ▼') : ''}`);
    a.href = listHref(key, active && data.order === 'desc' ? 'asc' : 'desc', 1);
    a.title = t('sortBy');
    th.replaceChildren(a);
  }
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
    cell(row, c.input_recorded ? `${c.input} (${t('recordedAs')}: ${c.input_recorded})` : (c.input ?? ''));
    for (const [, , node] of DATE_COLUMNS) cell(row, '', 'date').append(node(c.dates));
  }
  pager($('list-pager'), data.page, data.pages, p => listHref(data.sort, data.order, p));
}

// ---------------------------------------------------------------------------
// Replay. The ink JSON gives each stroke as [x, y, t, p] points in pen order,
// t in ms (null without a time channel) and p the pressure (null if none).
// A Player draws the ink at any time of its timeline; one requestAnimationFrame
// loop advances every playing Player or group. Nothing plays by itself when
// the system asks for reduced motion: the final ink is shown.

const SVG = 'http://www.w3.org/2000/svg';
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
const PAUSE_CAP = 250; // ms: longest pen-up pause in compressed mode
const UNIFORM_GAP = 250; // ms: pen-up pause without a time channel
const SPEEDS = [0.5, 1, 2, 4];
const replay = { speed: 1, compress: false, pressure: true };
try {
  Object.assign(replay, JSON.parse(localStorage.getItem('replay') || '{}'));
} catch { /* keep the defaults */ }
if (!SPEEDS.includes(replay.speed)) replay.speed = 1;

// Stroke width factor for pressure: the ink's own pressure range (5th to
// 95th percentile, so a tablet that never passes 0.7 still spans it) maps
// to ±40 % around the base width. A missing value, or ink whose pressure
// barely varies, draws at the base width.
const PRESSURE_SPAN = 0.4;
function pressureScale(ink) {
  const values = ink.strokes.flat().map(p => p[3]).filter(v => typeof v === 'number' && v > 0).sort((a, b) => a - b);
  if (values.length < 2) return () => 1;
  const lo = values[Math.floor(values.length * 0.05)];
  const hi = values[Math.min(values.length - 1, Math.floor(values.length * 0.95))];
  if (hi - lo < 0.05) return () => 1;
  return v => (typeof v === 'number' && v > 0
    ? 1 + PRESSURE_SPAN * Math.max(-1, Math.min(1, (2 * (v - lo)) / (hi - lo) - 1))
    : 1);
}

// Times of every point, the start and end of every stroke and the pen-up gap
// before it. Without times, the pen moves at a uniform speed along the path.
function timeline(ink, compress) {
  const [, , w, h] = ink.viewBox;
  const speed = Math.hypot(w, h) / 1200; // units per ms: the diagonal in 1.2 s
  const strokes = [];
  let clock = 0;
  let previous = null; // source time of the last point of the previous stroke
  for (const [index, pts] of ink.strokes.entries()) {
    if (!pts.length) continue;
    const source = [];
    for (let i = 0; i < pts.length; i++) {
      let v;
      if (ink.timed) v = pts[i][2];
      else v = i === 0 ? 0 : source[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]) / speed;
      source.push(i === 0 ? v : Math.max(v, source[i - 1])); // never back in time
    }
    let gap = strokes.length === 0 ? 0 : (ink.timed ? Math.max(0, source[0] - previous) : UNIFORM_GAP);
    if (compress) gap = Math.min(gap, PAUSE_CAP);
    const start = clock + gap;
    const times = source.map(v => start + v - source[0]);
    strokes.push({ pts, times, start, end: times[times.length - 1], gap, index }); // index: in ink.strokes
    clock = times[times.length - 1];
    previous = source[source.length - 1];
  }
  return { strokes, duration: Math.max(clock, 1) };
}

// The point of a stroke at time `time`, and the index of the last point before it.
function along(stroke, time) {
  const { pts, times } = stroke;
  let k = 0;
  while (k + 1 < times.length && times[k + 1] <= time) k++;
  if (k + 1 >= times.length) return { k, x: pts[k][0], y: pts[k][1] };
  const span = times[k + 1] - times[k];
  const f = span > 0 ? (time - times[k]) / span : 1;
  return {
    k,
    x: pts[k][0] + f * (pts[k + 1][0] - pts[k][0]),
    y: pts[k][1] + f * (pts[k + 1][1] - pts[k][1]),
  };
}

function svgEl(tag, attrs = {}) {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
}

const num = v => (Number.isFinite(v) ? v : 0);

// Display boxes of segmentation lines (top to bottom): each line's bounds
// padded by `pad`, except that where two neighbouring boxes overlap
// vertically (and side by side), both stop at the middle of the overlap.
function displayBoxes(lines, pad) {
  const boxes = lines.map(line => {
    const b = line?.box;
    if (!Array.isArray(b) || b.length !== 4 || !b.every(Number.isFinite)) return null;
    const [x0, y0, x1, y1] = b.map(num);
    return [x0 - pad, y0 - pad, x1 + pad, y1 + pad];
  });
  for (let i = 0; i + 1 < boxes.length; i++) {
    const a = boxes[i];
    const c = boxes[i + 1];
    if (!a || !c) continue;
    const sideBySide = a[0] < c[2] && c[0] < a[2];
    if (!sideBySide || a[3] <= c[1]) continue;
    const mid = (a[3] + c[1]) / 2;
    if (mid <= a[1] || mid >= c[3]) continue; // nested or reversed: leave as is
    a[3] = mid;
    c[1] = mid;
  }
  return boxes;
}

class Player {
  constructor(ink, label) {
    this.ink = ink;
    this.svg = svgEl('svg', {
      viewBox: ink.viewBox.map(num).join(' '), role: 'img', 'aria-label': label,
      fill: 'none', stroke: 'currentColor', 'stroke-linecap': 'round', 'stroke-linejoin': 'round',
      'stroke-width': num(ink.width), preserveAspectRatio: 'xMidYMid meet',
    });
    this.playing = false;
    this.order = false;
    this.lines = []; // segmentation lines: { box, strokes }
    this.boxesShown = true;
    this.active = null; // highlighted line, or null
    this.onchange = null;
    this.build();
    this.time = this.duration;
    this.render(this.time);
  }

  get duration() { return this.line.duration; }

  // (Re)build the SVG for the current settings; keeps the relative position.
  build() {
    const fraction = this.line ? this.time / this.line.duration : 1;
    this.line = timeline(this.ink, replay.compress);
    this.withPressure = replay.pressure && this.ink.pressure;
    this.svg.replaceChildren();
    const width = num(this.ink.width);
    const scale = this.withPressure ? pressureScale(this.ink) : () => 1;
    this.parts = this.line.strokes.map((s, i) => {
      const part = { stroke: s, shown: -2 };
      if (s.pts.length === 1) {
        part.dot = svgEl('circle', { cx: num(s.pts[0][0]), cy: num(s.pts[0][1]), r: width * 0.6, fill: 'currentColor', stroke: 'none' });
        this.svg.append(part.dot);
      } else if (this.withPressure) {
        part.group = svgEl('g');
        part.lines = s.pts.slice(1).map((p, j) => {
          const q = s.pts[j];
          const factor = (scale(q[3]) + scale(p[3])) / 2;
          const line = svgEl('line', {
            x1: num(q[0]), y1: num(q[1]), x2: num(p[0]), y2: num(p[1]),
            'stroke-width': (width * factor).toFixed(3),
          });
          part.group.append(line);
          return line;
        });
        this.svg.append(part.group);
      } else {
        part.poly = svgEl('polyline');
        this.svg.append(part.poly);
      }
      if (i > 0) {
        part.travel = svgEl('line', { class: 'travel', 'stroke-width': width / 2, 'stroke-dasharray': `${width} ${width * 1.5}` });
        this.svg.append(part.travel);
      }
      return part;
    });
    const size = Math.hypot(this.ink.viewBox[2], this.ink.viewBox[3]);
    this.numbers = svgEl('g', { class: 'order', stroke: 'none', 'font-size': (size * 0.045).toFixed(1) });
    this.line.strokes.forEach((s, i) => {
      const label = svgEl('text', { x: num(s.pts[0][0]), y: num(s.pts[0][1]) - size * 0.01 });
      label.textContent = String(i + 1);
      this.numbers.append(label);
    });
    this.numbers.setAttribute('display', this.order ? 'inline' : 'none');
    this.svg.append(this.numbers);
    // Line boxes of the segmentation, numbered top to bottom. Each box is its
    // line's own stroke bounds; where neighbours overlap (descenders over the
    // next line's ascenders), the shared band is split at its middle, so a
    // stroke is never inside two boxes' bands. Neighbours alternate colour and
    // dash. Labels sit in a left gutter outside the ink, vertically centred
    // on their box, on a small background.
    this.boxGroup = svgEl('g', { class: 'line-boxes' });
    this.boxRects = [];
    const [vx, vy, vw, vh] = this.ink.viewBox.map(num);
    const xh = num(this.ink.x_height) || size * 0.03;
    const font = Math.max(xh * 1.1, size * 0.022);
    const gutter = this.lines.length ? font * 2.4 : 0;
    this.svg.setAttribute('viewBox', [vx - gutter, vy, vw + gutter, vh].map(v => v.toFixed(1)).join(' '));
    const boxes = displayBoxes(this.lines, xh * 0.15);
    boxes.forEach((b, i) => {
      if (!b) return;
      const [x0, y0, x1, y1] = b;
      const alt = i % 2 === 1;
      const rect = svgEl('rect', {
        class: `line-box${alt ? ' alt' : ''}`, x: x0, y: y0, width: x1 - x0, height: y1 - y0,
        'stroke-width': width / 2,
        'stroke-dasharray': alt ? `${width * 0.6} ${width * 1.2}` : `${width * 2.5} ${width * 1.2}`,
      });
      rect.dataset.line = String(i);
      this.boxRects.push(rect);
      this.boxGroup.append(rect);
      const label = svgEl('g', { class: `line-label${alt ? ' alt' : ''}` });
      const cx = vx - gutter / 2;
      const cy = (y0 + y1) / 2;
      label.append(svgEl('rect', { class: 'line-label-bg', x: cx - font * 1.05, y: cy - font * 0.7,
        width: font * 2.1, height: font * 1.4, rx: font * 0.25, stroke: 'none' }));
      const text = svgEl('text', { x: cx, y: cy, 'text-anchor': 'middle', 'dominant-baseline': 'central',
        stroke: 'none', 'font-size': font.toFixed(1) });
      text.textContent = `${t('lineShort')}${i + 1}`;
      label.append(text);
      this.boxGroup.append(label);
    });
    this.boxGroup.setAttribute('display', this.boxesShown ? 'inline' : 'none');
    this.svg.append(this.boxGroup);
    this.highlight(this.active);
    this.tip = svgEl('circle', { class: 'tip', r: Math.min(width * 1.6, size * 0.02), display: 'none' });
    this.svg.append(this.tip);
    this.time = fraction * this.line.duration;
    if (this.parts.length) this.render(this.time);
  }

  // Segmentation lines ({ box, strokes }, strokes as indices in ink.strokes).
  showLines(lines) {
    this.lines = lines || [];
    this.active = null;
    this.build();
  }

  showBoxes(on) {
    this.boxesShown = on;
    this.boxGroup?.setAttribute('display', on ? 'inline' : 'none');
  }

  // Highlight one line: its box stands out and the other strokes fade.
  highlight(i) {
    const line = i === null || i === undefined ? null : this.lines[i];
    this.active = line ? i : null;
    const keep = line ? new Set(line.strokes || []) : null;
    for (const part of this.parts) {
      const dim = keep !== null && !keep.has(part.stroke.index);
      for (const e of [part.dot, part.group, part.poly, part.travel]) e?.classList.toggle('dim', dim);
    }
    for (const rect of this.boxRects || []) rect.classList.toggle('active', line !== null && rect.dataset.line === String(i));
  }

  showOrder(on) {
    this.order = on;
    this.numbers.setAttribute('display', on ? 'inline' : 'none');
  }

  // Draw the ink as it was at `time` ms of the timeline.
  render(time) {
    this.time = Math.max(0, Math.min(time, this.duration));
    const done = this.time >= this.duration;
    let tip = null;
    let previousEnd = null;
    for (const part of this.parts) {
      const s = part.stroke;
      // Pen up between the previous stroke and this one.
      if (part.travel) {
        const inGap = !done && this.time > s.start - s.gap && this.time < s.start && previousEnd;
        if (inGap) {
          const f = s.gap > 0 ? 1 - (s.start - this.time) / s.gap : 1;
          const x = previousEnd[0] + f * (s.pts[0][0] - previousEnd[0]);
          const y = previousEnd[1] + f * (s.pts[0][1] - previousEnd[1]);
          part.travel.setAttribute('x1', num(previousEnd[0]));
          part.travel.setAttribute('y1', num(previousEnd[1]));
          part.travel.setAttribute('x2', num(x));
          part.travel.setAttribute('y2', num(y));
          part.travel.setAttribute('display', 'inline');
          tip = { x, y, up: true };
        } else {
          part.travel.setAttribute('display', 'none');
        }
      }
      previousEnd = s.pts[s.pts.length - 1];
      let shown; // index of the last whole point drawn; -1 none; Infinity all
      let at = null;
      if (this.time >= s.end) shown = Infinity;
      else if (this.time < s.start) shown = -1;
      else {
        at = along(s, this.time);
        shown = at.k;
        tip = { x: at.x, y: at.y, up: false };
      }
      if (part.dot) {
        part.dot.setAttribute('display', shown >= 0 ? 'inline' : 'none');
      } else if (part.lines) {
        if (shown !== part.shown || at) {
          part.lines.forEach((line, j) => {
            const p = s.pts[j + 1];
            if (shown === Infinity || j < shown) {
              line.setAttribute('display', 'inline');
              line.setAttribute('x2', num(p[0]));
              line.setAttribute('y2', num(p[1]));
            } else if (at && j === shown) {
              line.setAttribute('display', 'inline');
              line.setAttribute('x2', num(at.x));
              line.setAttribute('y2', num(at.y));
            } else {
              line.setAttribute('display', 'none');
            }
          });
        }
      } else if (shown !== part.shown || at) {
        const pts = shown === Infinity ? s.pts : s.pts.slice(0, shown + 1);
        let text = pts.map(p => `${num(p[0])},${num(p[1])}`).join(' ');
        if (at) text += ` ${num(at.x)},${num(at.y)}`;
        part.poly.setAttribute('points', shown === -1 ? '' : text);
      }
      part.shown = at ? -2 : shown;
    }
    if (tip && !done) {
      this.tip.setAttribute('cx', num(tip.x));
      this.tip.setAttribute('cy', num(tip.y));
      this.tip.setAttribute('class', tip.up ? 'tip up' : 'tip');
      this.tip.setAttribute('display', 'inline');
    } else {
      this.tip.setAttribute('display', 'none');
    }
    this.ontime?.(this.time);
  }

  play() {
    stopGroup();
    if (this.time >= this.duration) this.render(0);
    this.playing = true;
    animate(this);
    this.onchange?.();
  }

  pause() {
    this.playing = false;
    animations.delete(this);
    this.onchange?.();
  }

  toggle() { this.playing ? this.pause() : this.play(); }

  restart() {
    this.render(0);
    this.play();
  }

  // Called by the animation loop with the elapsed time, speed applied.
  advance(dt) {
    if (!this.playing) return false;
    this.render(this.time + dt);
    if (this.time >= this.duration) {
      this.playing = false;
      this.onchange?.();
      return false;
    }
    return true;
  }
}

// Every visible sample from t = 0, together or one after the other.
class Group {
  constructor(list, sequence) {
    this.list = list;
    this.offsets = [];
    let at = 0;
    for (const p of list) {
      this.offsets.push(sequence ? at : 0);
      at += p.duration + 300;
    }
    this.duration = Math.max(0, ...list.map((p, i) => this.offsets[i] + p.duration));
    this.time = 0;
    this.playing = true;
    for (const p of list) {
      p.playing = false;
      animations.delete(p);
      p.render(0);
      p.onchange?.();
    }
  }

  advance(dt) {
    if (!this.playing) return false;
    this.time += dt;
    this.list.forEach((p, i) => p.render(this.time - this.offsets[i]));
    if (this.time >= this.duration) {
      this.stop();
      return false;
    }
    return true;
  }

  // Stopped early, every sample shows its whole ink again.
  stop() {
    this.playing = false;
    animations.delete(this);
    for (const p of this.list) if (p.time < p.duration) p.render(p.duration);
    if (group === this) group = null;
    $('replay-all').textContent = t('replayAll');
  }
}

const animations = new Set();
let frame = 0;
let lastFrame = 0;
let group = null;

function animate(a) {
  animations.add(a);
  if (!frame) {
    lastFrame = performance.now();
    frame = requestAnimationFrame(tick);
  }
}

function tick(now) {
  // At most 100 ms per frame, so a hidden tab does not jump ahead.
  const dt = Math.min(now - lastFrame, 100) * replay.speed;
  lastFrame = now;
  for (const a of [...animations]) if (a.advance(dt) === false) animations.delete(a);
  frame = animations.size ? requestAnimationFrame(tick) : 0;
}

function stopGroup() {
  if (group) group.stop();
}

function stopReplays() {
  stopGroup();
  for (const a of [...animations]) a.playing = false;
  animations.clear();
  players.clear();
}

function replayAll() {
  if (group) {
    stopGroup();
    return;
  }
  for (const p of players.values()) if (p.playing) p.pause();
  const list = [...players.values()];
  if (!list.length) return;
  group = new Group(list, $('replay-sequence').checked);
  $('replay-all').textContent = t('stopAll');
  animate(group);
}

// Speed, real time or compressed pauses, pressure width: the same settings
// in the capture page and in the large view.
function settingsControls(target) {
  target.replaceChildren();
  const speed = el('select', null, 'r-speed');
  for (const v of SPEEDS) {
    const o = el('option', `${String(v).replace('.', lang === 'fr' ? ',' : '.')}×`);
    o.value = String(v);
    speed.append(o);
  }
  speed.value = String(replay.speed);
  speed.addEventListener('change', () => setReplay({ speed: Number(speed.value) }));
  const mode = el('select', null, 'r-mode');
  for (const [v, k] of [['real', 'realTime'], ['compressed', 'compressed']]) {
    const o = el('option', t(k));
    o.value = v;
    mode.append(o);
  }
  mode.value = replay.compress ? 'compressed' : 'real';
  mode.addEventListener('change', () => setReplay({ compress: mode.value === 'compressed' }));
  const pressure = el('input', null, 'r-pressure');
  pressure.type = 'checkbox';
  pressure.checked = replay.pressure;
  pressure.addEventListener('change', () => setReplay({ pressure: pressure.checked }));
  const speedLabel = el('label', `${t('speed')} `);
  speedLabel.append(speed);
  const pressureLabel = el('label');
  pressureLabel.append(pressure, ` ${t('pressureWidth')}`);
  target.append(speedLabel, ' ', mode, ' ', pressureLabel);
}

function setReplay(change) {
  const rebuild = ('compress' in change && change.compress !== replay.compress) ||
    ('pressure' in change && change.pressure !== replay.pressure);
  Object.assign(replay, change);
  localStorage.setItem('replay', JSON.stringify(replay));
  for (const target of document.querySelectorAll('.replay-settings')) settingsControls(target);
  if (rebuild) {
    stopGroup();
    for (const p of [...players.values(), viewer.player].filter(Boolean)) {
      p.build();
      p.onchange?.();
    }
    if (viewer.player) viewerStrokes();
  }
}

// ---------------------------------------------------------------------------
// Large view of one sample: replay, timeline scrubber, stroke order and the
// list of strokes.

const viewer = { player: null };
const seconds = ms => `${(ms / 1000).toFixed(2).replace('.', lang === 'fr' ? ',' : '.')} s`;

// Per-line readings of a multi-line sample in the viewer: one row per line
// of the segmentation, the expected line and each model's reading of it.
// Hovering or focusing a row highlights that line's box and strokes.
function viewerLines(p, shown) {
  const target = $('viewer-lines');
  target.replaceChildren();
  const seg = shown?.segmentation;
  const lines = seg?.lines || [];
  $('viewer-boxes-label').hidden = !lines.length;
  target.hidden = !lines.length;
  if (!lines.length) return;
  const models = Object.entries(shown.analysis || {}).filter(([, r]) => r && (Array.isArray(r.lines) || r.error));
  const table = el('table', null, 'line-readings');
  table.append(el('caption', `${lines.length} ${t('linesFound')}, ${seg.expected} ${t('linesExpected')}` +
    (lines.length === seg.expected ? '' : ` — ${t('linesMismatch')}`)));
  const head = table.createTHead().insertRow();
  head.append(el('th', t('lineCol')), el('th', t('expectedLine')));
  for (const [tag] of models) head.append(el('th', modelName(tag)));
  const body = table.createTBody();
  const rows = Math.max(lines.length, ...models.map(([, r]) => r.lines?.length ?? 0));
  for (let i = 0; i < rows; i++) {
    const row = body.insertRow();
    row.tabIndex = 0;
    row.append(el('th', `${t('lineShort')}${i + 1}`, i % 2 === 1 ? 'alt' : null));
    const expected = models.map(([, r]) => r.lines?.[i]?.reference).find(x => typeof x === 'string');
    cell(row, expected ?? DASH, expected === undefined ? 'muted' : null);
    for (const [, r] of models) {
      const td = row.insertCell();
      const line = r.lines?.[i];
      if (r.error) td.append(el('span', r.error, 'error'));
      else if (!line) td.append(dash());
      else if (line.error) td.append(el('span', line.error, 'error'));
      else if (line.reference === null || line.reference === undefined) td.append(el('span', line.top || '∅', 'reading'));
      else {
        td.append(el('span', line.exact ? '✓ ' : '✗ ', line.exact ? 'ok' : 'ko'), diff(line.segments, line.top),
          el('span', ` ${pct(line.rate)}`, 'muted'));
      }
    }
    const on = () => { if (i < lines.length) p.highlight(i); row.classList.add('active'); };
    const off = () => { p.highlight(null); row.classList.remove('active'); };
    row.addEventListener('mouseenter', on);
    row.addEventListener('focus', on);
    row.addEventListener('mouseleave', off);
    row.addEventListener('blur', off);
  }
  target.append(table);
}

function viewerStrokes() {
  const p = viewer.player;
  const body = $('viewer-strokes').tBodies[0];
  body.replaceChildren();
  p.line.strokes.forEach((s, i) => {
    const row = body.insertRow();
    cell(row, i + 1);
    cell(row, seconds(s.start));
    cell(row, seconds(s.end - s.start));
    cell(row, s.pts.length);
    cell(row, i === 0 ? '' : seconds(s.gap));
    row.tabIndex = 0;
    const seek = () => {
      p.pause();
      p.render(s.start);
    };
    row.addEventListener('click', seek);
    row.addEventListener('keydown', event => {
      if (event.key === 'Enter') seek();
    });
  });
  const scrub = $('viewer-scrub');
  scrub.max = String(Math.ceil(p.duration));
  scrub.value = String(Math.round(p.time));
  $('viewer-untimed').hidden = p.ink.timed;
}

async function openViewer(id, sample) {
  const dialog = $('viewer');
  $('viewer-title').textContent = sample;
  const reference = $('viewer-reference');
  reference.replaceChildren();
  const shown = samplesShown.get(sample);
  if (shown?.math) reference.append(formula(shown.math, 'large'));
  const written = sampleTimeNode(shown);
  $('viewer-written').replaceChildren(...(written ? [`${t('writtenAt')} `, written] : []));
  const target = $('viewer-ink');
  target.replaceChildren();
  let ink;
  try {
    ink = await fetchInk(id, sample);
  } catch (e) {
    target.textContent = `⚠ ${e.message}`;
    if (!dialog.open) dialog.showModal();
    return;
  }
  stopGroup();
  const p = new Player(ink, `${t('inkOf')} ${sample}`);
  viewer.player = p;
  if (segmentations.get(sample)?.length) p.showLines(segmentations.get(sample));
  p.showBoxes($('viewer-boxes').checked);
  viewerLines(p, shown);
  p.showOrder($('viewer-order').checked);
  target.append(p.svg);
  p.onchange = () => { $('viewer-play').textContent = p.playing ? t('pause') : t('replay'); };
  p.ontime = time => {
    $('viewer-scrub').value = String(Math.round(time));
    $('viewer-time').textContent = `${seconds(time)} / ${seconds(p.duration)}`;
  };
  viewerStrokes();
  p.render(p.duration);
  p.onchange();
  if (!dialog.open) dialog.showModal();
  $('viewer-play').focus();
  if (!reducedMotion.matches) p.restart();
}

function closeViewer() {
  if (viewer.player) viewer.player.pause();
  viewer.player = null;
  $('viewer-ink').replaceChildren();
}

// ---------------------------------------------------------------------------
// Maths readings: the server sends MathML written by crates/math (the code
// of the site's prompt pages), the LaTeX as written and the canonical
// tokens. The MathML is rebuilt here element by element from a short list of
// presentation elements, with no attribute: nothing else from it reaches
// the page. If it is missing or unexpected, the LaTeX code is shown instead.

const MATHML = 'http://www.w3.org/1998/Math/MathML';
const MATH_ELEMENTS = new Set(['math', 'mrow', 'mi', 'mn', 'mo', 'mfrac', 'msqrt', 'mroot', 'msub', 'msup',
  'msubsup', 'munder', 'mover', 'munderover']);

function mathNode(source) {
  if (source.nodeType === Node.TEXT_NODE) return document.createTextNode(source.textContent);
  if (source.nodeType !== Node.ELEMENT_NODE || source.namespaceURI !== MATHML ||
    !MATH_ELEMENTS.has(source.localName)) throw new Error('unexpected MathML');
  const copy = document.createElementNS(MATHML, source.localName);
  for (const child of source.childNodes) copy.append(mathNode(child));
  return copy;
}

function mathml(text) {
  if (typeof text !== 'string' || !text.startsWith('<math')) return null;
  try {
    const doc = new DOMParser().parseFromString(text, 'application/xml');
    const root = doc.documentElement;
    if (doc.querySelector('parsererror') || root.localName !== 'math') return null;
    const math = mathNode(root);
    math.setAttribute('display', 'block');
    return math;
  } catch {
    return null;
  }
}

// A formula, and under it a closed « LaTeX code » with the LaTeX as written
// and the canonical tokens for debugging.
function formula(view, cls = '') {
  const box = el('div', null, `formula ${cls}`.trim());
  const rendered = view ? mathml(view.mathml) : null;
  if (rendered) box.append(rendered);
  else box.append(el('code', view?.latex || '∅'), el('span', ` ${t('notRendered')}`, 'muted'));
  if (view) {
    const details = el('details', null, 'latex');
    details.append(el('summary', t('latexCode')), el('code', view.latex));
    if (view.tokens && view.tokens !== view.latex) {
      const tokens = el('div', `${t('tokens')}${lang === 'fr' ? ' : ' : ': '}`, 'muted');
      tokens.append(el('code', view.tokens));
      details.append(tokens);
    }
    box.append(details);
  }
  return box;
}

// ---------------------------------------------------------------------------
// Capture page.

function stopPolling() {
  if (poll) clearInterval(poll);
  poll = null;
}

function dl(target, rows) {
  target.replaceChildren();
  for (const [k, v] of rows) {
    if (v === undefined || v === null || v === '') continue;
    const dd = el('dd');
    dd.append(v);
    target.append(el('dt', t(k)), dd);
  }
}

// Strokes per pointer type as the browser reported them, and how many of the
// mouse strokes had a pen's pressure (a pen tablet driver sending mouse events).
function pointers(m) {
  const counts = Object.entries(m.pointer_strokes || {}).map(([k, v]) => `${k} ${v}`).join(', ');
  return m.pen_as_mouse_strokes ? `${counts} (${m.pen_as_mouse_strokes} ${t('penAsMouse')})` : counts;
}

// A language or country code with its name in the page language, if the browser knows it.
function codeName(type, code) {
  try {
    const name = new Intl.DisplayNames([lang], { type }).of(code);
    return name && name !== code ? `${name} (${code})` : code;
  } catch { return code; }
}

function profileValue(field, v) {
  if (field === 'language') return v === 'other' ? t('other-language') : codeName('language', v);
  if (field === 'learnedIn') return codeName('region', v);
  return t(v);
}

// The writer profile of a capture (ADR 0042): not asked, skipped, or its answers.
function writerText(w) {
  if (!w) return t('writerNotAsked');
  const parts = [['language', 'writerLanguage'], ['learnedIn', 'writerLearnedIn'], ['handedness', 'writerHand']]
    .filter(([f]) => w[f]).map(([f, k]) => `${t(k)} ${profileValue(f, w[f])}`);
  return parts.length ? parts.join(' · ') : t('writerSkipped');
}

async function writerTables() {
  const data = await api('api/writers', { headers: headers() });
  const target = $('writer-tables');
  target.replaceChildren();
  for (const [field, key] of [['language', 'fieldLanguage'], ['learnedIn', 'fieldLearnedIn'], ['handedness', 'fieldHandedness']]) {
    const table = el('table', null, 'writer-table');
    table.createCaption().textContent = t(key);
    const head = table.createTHead().insertRow();
    for (const h of ['groupValue', 'writers', 'uploads', 'samples']) head.append(el('th', t(h)));
    const body = table.createTBody();
    for (const r of data.fields?.[field] ?? []) {
      const row = body.insertRow();
      cell(row, ['not asked', 'not stated'].includes(r.value) ? t(r.value) : profileValue(field, r.value));
      cell(row, r.writers);
      cell(row, r.uploads);
      cell(row, r.samples);
    }
    target.append(table);
  }
}

function metaRows(m) {
  const input = m.input?.guessed && m.input.guessed !== m.input.method
    ? `${m.input.method} (${t('guessed')}: ${m.input.guessed})` : m.input?.method;
  const inputShown = m.input?.corrected
    ? `${input} (${t('correctedOn')} ${m.input.corrected.at.slice(0, 10)}, ${t('recordedAs')}: ${m.input.recorded}; ${m.input.corrected.note})`
    : input;
  const guides = m.guides?.samples
    ? `${m.guides.samples} ${t('withGuides')}` +
      (m.guides.x_height ? `, ${t('xHeight')} ${m.guides.x_height.map(x => Math.round(x)).join('–')} px` : '')
    : t('none');
  const run = m.run ? `${m.run.set}: ${m.run.exact}/${m.run.count} ${t('exact').toLowerCase()}, CER ${pct(m.run.cer)}` : null;
  const source = {
    extracted: t('extracted'), 'raw-inkml': t('rawInkml'), 'raw-inkml-derived': t('rawDerived'),
  }[m.source] ?? '';
  const verified = m.verified ? t('listed') : t('notListed');
  const list = [m.list, m.set !== m.list ? m.set : null, m.prompts ? `v${m.prompts.version}` : null,
    m.split ? `(${m.split})` : null, m.draw ? `${m.draw.pool} · ${m.draw.category}` : null].filter(Boolean).join(' · ');
  return [
    ['type', m.kind], ['list', list], ['licence', m.licence ?? t('none')],
    ['uses', uses(m.uses) + (m.own ? ` — ${t('own')}` : '')], ['inputMethod', inputShown],
    ['device', m.device], ['language', m.language], ['guides', guides],
    ['pressure', m.pressure ? `${m.pressure.min.toFixed(3)} – ${m.pressure.max.toFixed(3)}` : t('none')],
    ['pointers', pointers(m)],
    ['counts', `${m.counts.samples} ${t('samples').toLowerCase()}, ${m.counts.confirmed} ${t('confirmed')}, ` +
      `${m.counts.strokes} ${t('strokes')}`],
    ['readingTypes', Object.entries(m.output_types || {}).map(([k, v]) => `${k} ${v}`).join(', ')],
    ['run', run], ['source', [source, m.source === 'extracted' ? '' : verified].filter(Boolean).join(' · ')],
    ['lines', m.lines ? (m.lines === 'multi' ? t('multiLine') : t('singleLine')) : null],
    // A run of a session ZIP: the session id, its place, samples removed by the writer.
    ['session', m.session ? `${m.session.id} · ${t('sessionRun')} ${m.session.index}/${m.session.runs}` +
      (m.session.removed ? ` · ${m.session.removed} ${t('sessionRemoved')}` : '') : null],
    ['writer', writerText(m.writer)],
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
  const blockedText = a.read_once_dev ? t('readOnceDevBlocked') : t('testListBlocked');
  button.title = a.blocked ? blockedText : '';
  const progress = $('progress');
  progress.hidden = !busy;
  if (busy) {
    progress.max = Math.max(1, a.status.total || 1);
    progress.value = a.status.done || 0;
  }
  const parts = [];
  if (a.blocked) {
    state.textContent = blockedText;
    state.className = 'blocked';
    $('aggregates').hidden = true;
    $('progress').hidden = true;
    return false;
  }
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
  // The diagnostic list: one table per tag, every model side by side.
  const tags = $('diagnostic');
  tags.replaceChildren();
  tags.hidden = !a.diagnostic || !a.aggregates;
  if (a.diagnostic) state.textContent = [state.textContent, t('diagnosticNote')].filter(Boolean).join(' · ');
  for (const [key, head] of [['by_category', 'byCategory'], ['by_step', 'byStep'], ['by_vocabulary', 'byVocabulary']]) {
    const models = Object.entries(a.aggregates || {}).filter(([, g]) => g[key]);
    if (!models.length) continue;
    const table = el('table', null, 'diagnostic');
    const headRow = table.createTHead().insertRow();
    cell(headRow, t(head));
    for (const [model] of models) cell(headRow, modelName(model));
    const names = [...new Set(models.flatMap(([, g]) => Object.keys(g[key])))];
    const tbody = table.createTBody();
    for (const name of names) {
      const row = tbody.insertRow();
      cell(row, key === 'by_step' ? `${t('step')} ${name}` : name);
      for (const [, g] of models) {
        const v = g[key][name];
        cell(row, v ? `${v.exact}/${v.samples}, ${pct(v.rate)}` : '–');
      }
    }
    tags.append(table);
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
  head.append(kind === 'math' ? (r.math ? formula(r.math, 'reading') : el('code', r.top || '∅')) : diff(r.segments, r.top));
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
  if (Array.isArray(r.lines) && kind !== 'math') {
    const ol = el('ol', null, 'lines');
    for (const line of r.lines) {
      const li = el('li');
      if (line.error) li.append(el('span', line.error, 'error'));
      else if (line.reference === null || line.reference === undefined) li.append(el('span', line.top || '∅', 'reading'));
      else {
        li.append(el('span', line.exact ? '✓ ' : '✗ ', line.exact ? 'ok' : 'ko'), diff(line.segments, line.top),
          el('span', ` ${pct(line.rate)}`, 'muted'));
      }
      ol.append(li);
    }
    div.append(ol);
  }
  const cats = categoryText(r.categories);
  if (cats) div.append(el('div', cats, 'cats'));
  return div;
}

const samplesShown = new Map(); // sample id → its data on the capture page shown
const segmentations = new Map(); // sample id → segmentation lines of its analysis ({ box, strokes })
const inkCache = new Map(); // sample id → ink JSON of the capture page shown
const players = new Map(); // sample id → Player of the cards shown

async function fetchInk(id, sample) {
  const key = `${id}\u0000${sample}`;
  if (!inkCache.has(key)) {
    inkCache.set(key, (async () => {
      const response = await fetch(`api/ink?id=${encodeURIComponent(id)}&sample=${encodeURIComponent(sample)}&format=json`,
        { credentials: 'same-origin', cache: 'no-store', headers: headers() });
      if (!response.ok) throw new Error(response.status);
      return response.json();
    })());
    inkCache.get(key).catch(() => inkCache.delete(key));
  }
  return inkCache.get(key);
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
  // The ink: a click, Enter or Space replays it.
  const ink = el('div', null, 'ink');
  ink.tabIndex = 0;
  ink.setAttribute('role', 'button');
  ink.setAttribute('aria-label', `${t('replayInk')} ${s.id}`);
  div.append(ink);
  const controls = el('div', null, 'ink-controls');
  const play = el('button', t('replay'));
  play.type = 'button';
  play.disabled = true;
  const enlarge = el('button', t('enlarge'));
  enlarge.type = 'button';
  enlarge.addEventListener('click', () => openViewer(data.meta.id, s.id));
  const untimed = el('span', t('untimed'), 'untimed');
  untimed.hidden = true;
  controls.append(play, ' ', enlarge, ' ', untimed);
  div.append(controls);
  fetchInk(data.meta.id, s.id).then(json => {
    const player = new Player(json, `${t('inkOf')} ${s.id}`);
    players.set(s.id, player);
    const lines = s.segmentation?.lines || [];
    segmentations.set(s.id, lines);
    if (lines.length) player.showLines(lines);
    ink.append(player.svg);
    untimed.hidden = json.timed;
    play.disabled = false;
    player.onchange = () => { play.textContent = player.playing ? t('pause') : t('replay'); };
    play.addEventListener('click', () => player.toggle());
    ink.addEventListener('click', () => player.toggle());
    ink.addEventListener('keydown', event => {
      if (event.key === ' ' || event.key === 'Enter') {
        event.preventDefault();
        player.toggle();
      }
    });
  }).catch(() => { ink.textContent = '⚠'; });
  const info = el('dl');
  const rows = [[t('prompt'), s.prompt]];
  const flat = v => String(v ?? '').replace(/\s+/g, ' ');
  if (s.math) rows.push([t('reference'), formula(s.math)]);
  else if (flat(s.reference) !== flat(s.prompt)) rows.push([t('reference'), s.reference]);
  const written = sampleTimeNode(s);
  if (written) rows.push([t('writtenAt'), written]);
  if (s.output_type) rows.push([t('type'), s.output_type]);
  // Multi-line: the split of the sample's prompt, from the prompt list.
  if (s.split) rows.push([t('split'), s.split]);
  if (s.reading?.math) {
    const dd = formula(s.reading.math);
    dd.append(el('span', pct(s.reading.cer), 'muted'));
    rows.push([t('stored'), dd]);
  } else if (s.reading) rows.push([t('stored'), `${s.reading.text ?? '∅'} (${pct(s.reading.cer)})`]);
  if (s.adapted_reading) rows.push([t('adapted'), `${s.adapted_reading.text ?? '∅'} (${pct(s.adapted_reading.cer)})`]);
  if (!s.confirmed) rows.push(['', `${t('confirmed')}: ${t('no')}`]);
  for (const [k, v] of rows) {
    const dd = el('dd', v instanceof Node ? null : v);
    if (v instanceof Node) dd.append(v);
    info.append(el('dt', k), dd);
  }
  div.append(info);
  samplesShown.set(s.id, s);
  if (!s.confirmed && data.meta.source?.startsWith('raw-inkml')) div.append(el('div', t('notConfirmed'), 'untimed'));
  if (s.segmentation) {
    const c = s.segmentation;
    div.append(el('div', `${c.lines.length} ${t('linesFound')}, ${c.expected} ${t('linesExpected')}`,
      c.lines.length === c.expected ? 'muted' : 'untimed'));
  } else if (s.lines > 1) {
    div.append(el('div', t('multilinePending'), 'untimed'));
  }
  for (const [tag, r] of Object.entries(s.analysis || {})) div.append(modelBlock(tag, r, data.meta.kind));
  return div;
}

// Bind the form to one loaded page. Discard drafts and ignore stale replies
// when changing captures, paging, switching credentials or leaving the view.
let captureRevision = 0;
function resetSender() {
  captureRevision++;
  $('add-sender').open = false;
  $('add-sender').hidden = $('sender-saved').hidden = true;
  $('capture-sender').reset();
  $('sender-error').textContent = '';
  $('capture-from').disabled = $('save-sender').disabled = false;
}

async function saveSender(event) {
  event.preventDefault();
  if (!signedIn || !current || $('add-sender').hidden || $('save-sender').disabled) return;
  const revision = captureRevision;
  const { id, sha256 } = current.meta;
  const from = $('capture-from').value.trim();
  $('capture-from').disabled = $('save-sender').disabled = true;
  $('sender-error').textContent = '';
  try {
    const saved = await api('api/capture/sender', {
      method: 'POST', body: JSON.stringify({ id, sha256, from }),
      headers: headers({ 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }),
    });
    if (revision !== captureRevision) return;
    if (saved.recorded !== true) throw new Error();
    resetSender();
    $('sender-saved').hidden = false;
  } catch {
    if (revision !== captureRevision) return;
    $('sender-error').textContent = t('senderFailed');
    $('capture-from').disabled = $('save-sender').disabled = false;
  }
}

async function capturePage(id, page) {
  resetSender();
  const revision = captureRevision;
  stopReplays();
  $('detail-error').textContent = '';
  $('detail-title').textContent = id;
  $('grid').replaceChildren();
  if (!current || current.meta.id !== id) {
    selected.clear();
    inkCache.clear();
  }
  let data;
  try {
    data = await api(`api/capture?id=${encodeURIComponent(id)}&page=${page}`, { headers: headers() });
  } catch (e) {
    if (revision !== captureRevision) return;
    $('detail-error').textContent = e.message;
    $('meta').replaceChildren();
    return;
  }
  if (revision !== captureRevision) return;
  current = data;
  $('sender-saved').hidden = !data.sender?.recorded;
  $('add-sender').hidden = data.sender?.recorded !== false;
  $('sender-scope').textContent = t(data.sender?.session ? 'sessionSender' : 'oneSender');
  dl($('dates'), dateRows(data.dates));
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
  $('replay-bar').hidden = data.samples.length === 0;
}

async function analyse() {
  if (!current) return;
  const id = current.meta.id;
  let confirm = '';
  // The diagnostic list's analysis reads its dev samples only.
  if (current.reads_test && !current.analysis?.diagnostic) {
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
  const theme = $('theme');
  theme.value = themeChoice();
  theme.addEventListener('change', () => {
    localStorage.setItem('theme', theme.value);
    applyTheme();
  });
  for (const target of document.querySelectorAll('.replay-settings')) settingsControls(target);
  $('replay-all').addEventListener('click', replayAll);
  const dialog = $('viewer');
  $('viewer-close').addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', closeViewer);
  $('viewer-play').addEventListener('click', () => viewer.player?.toggle());
  $('viewer-restart').addEventListener('click', () => viewer.player?.restart());
  $('viewer-order').addEventListener('change', event => viewer.player?.showOrder(event.target.checked));
  $('viewer-boxes').addEventListener('change', event => viewer.player?.showBoxes(event.target.checked));
  $('viewer-scrub').addEventListener('input', event => {
    const p = viewer.player;
    if (!p) return;
    p.pause();
    p.render(Number(event.target.value));
  });
  // Space plays or pauses anywhere in the large view, except on a button,
  // where it presses the button.
  dialog.addEventListener('keydown', event => {
    if (event.key !== ' ' || event.target.closest('button, select')) return;
    if (event.target.matches('input[type=checkbox]')) return;
    event.preventDefault();
    viewer.player?.toggle();
  });
  $('lang').addEventListener('click', () => {
    lang = lang === 'fr' ? 'en' : 'fr';
    sessionStorage.setItem('lang', lang);
    translate();
    updateSendLabel();
    for (const target of document.querySelectorAll('.replay-settings')) settingsControls(target);
    route().catch(() => {});
  });
  // The proxy's sign-out link, written by the server when `logout_url` is set,
  // so it shows even before the token is entered.
  const logout = $('logout');
  if (logout.getAttribute('href')) logout.hidden = false;
  logout.addEventListener('click', () => {
    clearBatch();
    signedIn = false;
    token = '';
    sessionStorage.removeItem('token');
  });
  $('forget').addEventListener('click', () => {
    clearBatch();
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
  $('zip-batch').addEventListener('submit', submitBatch);
  $('sender-from').addEventListener('input', updateSendLabel);
  $('cancel-zips').addEventListener('click', clearBatch);
  const drop = $('drop');
  drop.addEventListener('dragover', event => { event.preventDefault(); drop.classList.add('over'); });
  drop.addEventListener('dragleave', () => drop.classList.remove('over'));
  drop.addEventListener('drop', event => {
    event.preventDefault();
    drop.classList.remove('over');
    stageFiles([...event.dataTransfer.files]);
  });
  $('files').addEventListener('change', event => {
    stageFiles([...event.target.files]);
    event.target.value = '';
  });
  $('capture-sender').addEventListener('submit', saveSender);
  $('analyse').addEventListener('click', analyse);
  $('style-compute').addEventListener('click', styleCompute);
  $('style-download').addEventListener('click', styleDownload);
  $('style-generate-form').addEventListener('submit', styleGenerate);
  $('style-same').addEventListener('click', styleSameText);
  // Opening the generation panel shows the default view once.
  $('style-generate').addEventListener('toggle', () => {
    if ($('style-generate').open && !$('style-preview').childElementCount) styleSameText();
  });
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
