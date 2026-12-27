//! `inkinbox`: ingest capture ZIPs, or serve the private upload page.
use inkcommons_inbox::config::{self, Config};
use inkcommons_inbox::ingest::Context;
use inkcommons_inbox::{consent, models, registry, server};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
usage:
  inkinbox ingest [--config FILE] [--from ADDRESS] [--received YYYY-MM-DD] [--subject TEXT] [--notice V] ZIP...
      check, classify and file ZIPs; one JSON report per line; the sender details go to the consent register only
  inkinbox serve [--config FILE] [--bind IP] [--port N] [--allow-any-address]
  inkinbox token [--config FILE] [--rotate]   create (or replace) the upload token, print where it is
  inkinbox show-token [--config FILE]         print the upload token
  inkinbox analyse [--config FILE] [--read-test-once] ID   read a filed capture with the current models (run by the page at nice 19);
      a final maths test list (math-v1, math-v3, or math-v4, math-v5 or math-v6 with test prompts) or a multi-line capture with test prompts needs --read-test-once: its one reading, for the final report
      the M8.18d dev list (math-v7) needs it too: its one reading, after training
  inkinbox read-lines [--config FILE] [--read-test-once] ID OUT NAME=DIR...   read a one-line capture with local line models
      (model.safetensors, model.alphabet.txt, lm/ with fr.lex and en.lex), site decoder, each sample's output type,
      decoding arms plain, lexicon, tta and lexicon_tta (M2.10); one private JSON line per reading in OUT (new, mode 600)
  inkinbox models status|fetch [TAG...] [--config FILE]   pinned model bundles in [analysis] model_cache
  inkinbox models import TAG FILE... [--config FILE]     reuse local copies, matched by SHA-256
  inkinbox registry list [--route eval|train|exclude] [--config FILE]   current routes, one JSON line per sample
  inkinbox registry route ID --route eval|train|exclude|clear [--split S] [--samples A,B] [--note TEXT]
      [--confirm-test] [--by NAME] [--config FILE]   record a decision, with the page's rules
  inkinbox consent add SHA256 [--from ADDRESS] [--received YYYY-MM-DD] [--subject TEXT] [--notice V] [--config FILE]
      record the sender of a ZIP already filed (SHA-256 of the uploaded ZIP), in the private consent register
  inkinbox consent restricted [--config FILE]   captures whose writer withdrew training, one JSON line each (no personal data)
  inkinbox consent notice ENTRY|SHA256 VERSION [--config FILE]   set or correct the notice version of an entry
  inkinbox consent terms [--today YYYY-MM-DD] [--confirm] [--config FILE]   entries past their term: contributions
      3 years after the writer's last one (erase them with request), reduced proofs 5 years after erasure (purged with --confirm)
  inkinbox registry correct ID --input METHOD --note TEXT [--by NAME] [--config FILE]   a correction declared by the
      writer after the upload; the received ZIP stays byte-identical
  inkinbox graphometry profile (--own | CAPTURE...) --out PROFILE.json [--report PROFILE.html] [--lang fr|en]
      [--model TAG|DIR | --no-align] [--force] [--config FILE]   style profile of one writer from training-routed
      samples only (ADR 0043); texts are aligned to the ink with the line model (default m2.10-preview),
      low-confidence alignments are dropped; personal data: mode 600, refused inside a Git working tree without --force
  inkinbox request [ADDRESS] [--date YYYY-MM-DD] [--subject TEXT] [--entry ID]
      list|export OUT|restrict|erase|rename NAME|rename --anonymous
      [--confirm] [--reason withdrawal|expiry|rejected] [--by NAME] [--config FILE]
      a writer's request, found by sender address or by date and subject: list (terminal only), export (ZIPs and
      access report, new folder, mode 700), restrict (no more training), erase, rename (credit; the ZIP is never
      changed); restrict, erase and rename are dry runs without --confirm (docs/data/requests.md)

The configuration defaults to $INKCOMMONS_INGEST_CONFIG, else
~/.config/inkcommons/ingest.toml. $INKCOMMONS_PRIVATE overrides private_root.
See docs/data/ingest.md.";

struct Args {
    command: String,
    config: Option<PathBuf>,
    bind: Option<String>,
    port: Option<u16>,
    allow_any: bool,
    rotate: bool,
    route: Option<String>,
    split: Option<String>,
    samples: Option<String>,
    note: Option<String>,
    confirm_test: bool,
    read_test_once: bool,
    by: Option<String>,
    from: Option<String>,
    received: Option<String>,
    subject: Option<String>,
    notice: Option<String>,
    date: Option<String>,
    entry: Option<String>,
    reason: Option<String>,
    confirm: bool,
    anonymous: bool,
    input: Option<String>,
    today: Option<String>,
    own: bool,
    force: bool,
    out: Option<PathBuf>,
    report: Option<PathBuf>,
    lang: Option<String>,
    model: Option<String>,
    no_align: bool,
    files: Vec<PathBuf>,
}

fn parse() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let command = it.next().ok_or(USAGE)?;
    let mut args = Args {
        command,
        config: None,
        bind: None,
        port: None,
        allow_any: false,
        rotate: false,
        route: None,
        split: None,
        samples: None,
        note: None,
        confirm_test: false,
        read_test_once: false,
        by: None,
        from: None,
        received: None,
        subject: None,
        notice: None,
        date: None,
        entry: None,
        reason: None,
        confirm: false,
        anonymous: false,
        input: None,
        today: None,
        own: false,
        force: false,
        out: None,
        report: None,
        lang: None,
        model: None,
        no_align: false,
        files: Vec::new(),
    };
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--config" => args.config = Some(value("--config")?.into()),
            "--bind" => args.bind = Some(value("--bind")?),
            "--port" => args.port = Some(value("--port")?.parse().map_err(|_| "invalid --port")?),
            "--allow-any-address" => args.allow_any = true,
            "--rotate" => args.rotate = true,
            "--route" => args.route = Some(value("--route")?),
            "--split" => args.split = Some(value("--split")?),
            "--samples" => args.samples = Some(value("--samples")?),
            "--note" => args.note = Some(value("--note")?),
            "--by" => args.by = Some(value("--by")?),
            "--from" => args.from = Some(value("--from")?),
            "--received" => args.received = Some(value("--received")?),
            "--subject" => args.subject = Some(value("--subject")?),
            "--notice" => args.notice = Some(value("--notice")?),
            "--date" => args.date = Some(value("--date")?),
            "--entry" => args.entry = Some(value("--entry")?),
            "--reason" => args.reason = Some(value("--reason")?),
            "--confirm" => args.confirm = true,
            "--anonymous" => args.anonymous = true,
            "--input" => args.input = Some(value("--input")?),
            "--today" => args.today = Some(value("--today")?),
            "--own" => args.own = true,
            "--force" => args.force = true,
            "--out" => args.out = Some(value("--out")?.into()),
            "--report" => args.report = Some(value("--report")?.into()),
            "--lang" => args.lang = Some(value("--lang")?),
            "--model" => args.model = Some(value("--model")?),
            "--no-align" => args.no_align = true,
            "--confirm-test" => args.confirm_test = true,
            "--read-test-once" => args.read_test_once = true,
            "-h" | "--help" => return Err(USAGE.into()),
            s if s.starts_with('-') => return Err(format!("unknown option {s}\n{USAGE}")),
            s => args.files.push(s.into()),
        }
    }
    Ok(args)
}

fn context(config: &Config) -> Result<Context, String> {
    let mut ctx = Context::new(config.private_root()?);
    ctx.checkout = config.recognition_checkout.clone();
    ctx.rebuild_math = config.rebuild_math.unwrap_or(true);
    ctx.own_captures = config.own_captures.clone();
    ctx.limits.max_zip = config.serve.max_upload_mib.min(1024) * 1024 * 1024;
    Ok(ctx)
}

fn main_inner() -> Result<ExitCode, String> {
    let args = parse()?;
    let path = match &args.config {
        Some(p) => p.clone(),
        None => config::default_path()?,
    };
    match args.command.as_str() {
        "ingest" => {
            if args.files.is_empty() {
                return Err(USAGE.into());
            }
            let config = Config::load(&path)?;
            let ctx = context(&config)?;
            let user = std::env::var("USER").unwrap_or_else(|_| "cli".into());
            // Checked before any ZIP is filed.
            let sender = consent::Sender::new(
                args.from.as_deref(),
                args.received.as_deref(),
                args.subject.as_deref(),
                args.notice.as_deref().or(config.notice.as_deref()),
            )?;
            let mut rejected = false;
            for file in &args.files {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let report = inkcommons_inbox::ingest::ingest_file(
                    &ctx,
                    file,
                    &name,
                    &format!("{user} (cli)"),
                );
                rejected |= report["status"] == "rejected";
                let mut report = report;
                // After the log line: the register is never in the log.
                if !sender.is_empty() && report["status"] != "rejected" {
                    report["consent_register"] = match report["sha256"]
                        .as_str()
                        .ok_or_else(|| "no SHA-256".to_string())
                        .and_then(|sum| {
                            consent::record(&ctx, sum, &sender, &format!("{user} (cli)"))
                        }) {
                        Ok(id) => serde_json::json!({"entry": id}),
                        Err(e) => serde_json::json!({"error": e}),
                    };
                }
                println!("{report}");
            }
            Ok(if rejected {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            })
        }
        "token" => {
            config::ensure_token(&path, args.rotate)?;
            println!(
                "token stored in {} (mode 600); show it with: inkinbox show-token",
                path.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        "show-token" => {
            let config = Config::load(&path)?;
            println!(
                "{}",
                config.token.ok_or("no token yet: run inkinbox token")?
            );
            Ok(ExitCode::SUCCESS)
        }
        "serve" => {
            let token = config::ensure_token(&path, false)?;
            let mut config = Config::load(&path)?;
            if let Some(b) = args.bind {
                config.serve.bind = b;
            }
            if let Some(p) = args.port {
                config.serve.port = p;
            }
            let addr = config.serve.address(args.allow_any)?;
            let ctx = context(&config)?;
            ctx.prepare()?;
            let mut app = server::App::new(config.serve.clone(), ctx, token)?;
            app.analysis = config.analysis.settings()?;
            app.notice = config.notice.clone().unwrap_or_default();
            app.own_names = config.own_names.clone();
            // The page starts analyses as a separate process at the lowest priority.
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            app.analyse_command = vec![
                "nice".into(),
                "-n".into(),
                "19".into(),
                exe.to_string_lossy().into_owned(),
                "analyse".into(),
                "--config".into(),
                path.to_string_lossy().into_owned(),
            ];
            let listener = server::bind(addr)?;
            eprintln!(
                "inkinbox: listening on http://{addr}{}/ ({:?} auth{}); token in {}",
                app.base,
                app.serve.auth,
                if app.serve.require_token || app.serve.auth == config::AuthMode::Token {
                    " + token"
                } else {
                    ""
                },
                path.display()
            );
            server::run(&listener, &app);
            Ok(ExitCode::SUCCESS)
        }
        "graphometry" => {
            use inkcommons_graphometry::{profile::Options, report};
            use inkcommons_inbox::graphometry as g;
            let Some((sub, ids)) = args.files.split_first() else {
                return Err(USAGE.into());
            };
            let out = args.out.as_ref().ok_or("give --out PROFILE.json")?;
            if sub.as_os_str() != "profile" || args.own == !ids.is_empty() {
                return Err(format!("give --own or capture ids, not both\n{USAGE}"));
            }
            let lang = match args.lang.as_deref() {
                None => report::Lang::En,
                Some(l) => report::Lang::parse(l).ok_or("--lang is fr or en")?,
            };
            // Refuse before reading anything.
            for p in std::iter::once(out).chain(args.report.as_ref()) {
                if let (Some(tree), false) = (g::git_tree(p), args.force) {
                    return Err(format!(
                        "{} is inside the Git working tree {}: pass --force to write there",
                        p.display(),
                        tree.display()
                    ));
                }
            }
            let config = Config::load(&path)?;
            let root = config.private_root()?;
            let ctx = context(&config)?;
            let sel = if args.own {
                g::Selection::Own
            } else {
                g::Selection::Captures(
                    ids.iter()
                        .map(|i| i.to_string_lossy().into_owned())
                        .collect(),
                )
            };
            let mut collected = g::collect(&ctx, &root, &sel)?;
            if collected.samples.is_empty() {
                return Err(format!(
                    "no training-routed sample in {} capture(s); left out: {:?}; captures refused: {:?}",
                    collected.captures, collected.excluded, collected.refused
                ));
            }
            if !args.no_align {
                let model = alignment_model(&config, args.model.as_deref())?;
                g::align_all(&mut collected, &model, Default::default());
            }
            let (date, _) = inkcommons_inbox::util::now();
            let opts = Options {
                created: date.chars().take(7).collect(),
                ..Options::default()
            };
            let profile = g::build(&collected, &opts);
            let json = serde_json::to_string_pretty(&profile).map_err(|e| e.to_string())?;
            g::write_private(out, json.as_bytes(), args.force)?;
            if let Some(r) = &args.report {
                g::write_private(r, report::render(&profile, lang).as_bytes(), args.force)?;
            }
            // Counts and availability only: no measured value on the terminal.
            let available: Vec<&String> = profile["measures"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter(|(_, v)| v["status"] != "unavailable")
                        .map(|(k, _)| k)
                        .collect()
                })
                .unwrap_or_default();
            eprintln!(
                "{} sample(s) from {} capture(s); left out: {:?}; captures refused: {:?}; alignment: {:?}; measures available: {}",
                collected.samples.len(),
                collected.captures,
                collected.excluded,
                collected.refused,
                collected.alignment,
                if available.is_empty() {
                    "none".into()
                } else {
                    available
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
            println!("{}", out.display());
            if let Some(r) = &args.report {
                println!("{}", r.display());
            }
            eprintln!("{}", g::REMINDER);
            Ok(ExitCode::SUCCESS)
        }
        "read-lines" => {
            let [id, out, models @ ..] = args.files.as_slice() else {
                return Err(USAGE.into());
            };
            let models: Vec<(String, PathBuf)> = models
                .iter()
                .map(|m| {
                    let m = m.to_string_lossy();
                    m.split_once('=')
                        .filter(|(n, d)| !n.is_empty() && !d.is_empty())
                        .map(|(n, d)| (n.to_string(), PathBuf::from(d)))
                        .ok_or_else(|| format!("expected NAME=DIR, got {m}"))
                })
                .collect::<Result<_, _>>()?;
            if models.is_empty() || out.exists() {
                return Err("give NAME=DIR models and a new output file".into());
            }
            let config = Config::load(&path)?;
            let ctx = context(&config)?;
            let id = id.to_string_lossy();
            let l = inkcommons_inbox::store::open(&ctx, &id)?;
            if registry::test_list(&l.capture) && !args.read_test_once {
                return Err(format!(
                    "{id} holds test prompts, read once only for the final report: pass --read-test-once"
                ));
            }
            let rows = inkcommons_inbox::analysis::read_lines(&l, &models)?;
            let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
            inkcommons_inbox::util::write_new(out, text.as_bytes()).map_err(|e| e.to_string())?;
            // Counts only: the readings stay in the private output file.
            println!(
                "{} readings of {} models in {}",
                rows.len(),
                models.len(),
                out.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        "analyse" => {
            let [id] = args.files.as_slice() else {
                return Err(USAGE.into());
            };
            let config = Config::load(&path)?;
            let ctx = context(&config)?;
            let settings = config.analysis.settings()?;
            let id = id.to_string_lossy();
            let l = inkcommons_inbox::store::open(&ctx, &id)?;
            // The diagnostic list (math-v5): its dev samples only, always.
            if registry::test_list(&l.capture)
                && !registry::diagnostic(&l.capture)
                && !args.read_test_once
            {
                return Err(format!(
                    "{id} is a final test list (math-v1, math-v3, or math-v4, math-v5 or math-v6 test prompts, or multi-line test prompts), read once only for the \
                     final report: pass --read-test-once to make that one reading"
                ));
            }
            // The M8.18d dev list: one reading, after training, with the same flag.
            if registry::read_once_dev(&l.capture) && !args.read_test_once {
                return Err(format!(
                    "{id} is the M8.18d dev list (math-v7), read once only after training: \
                     pass --read-test-once to make that one reading"
                ));
            }
            let results = inkcommons_inbox::analysis::run(&ctx, &settings, &id)?;
            // Aggregates only: the per sample readings stay in results.json.
            println!("{}", results["aggregates"]);
            Ok(ExitCode::SUCCESS)
        }
        "models" => {
            let config = Config::load(&path)?;
            let settings = config.analysis.settings()?;
            let cache = settings.model_cache.clone();
            let words: Vec<String> = args
                .files
                .iter()
                .map(|f| f.to_string_lossy().into_owned())
                .collect();
            let need_cache = || cache.clone().ok_or("set [analysis] model_cache first");
            match words.first().map(String::as_str) {
                Some("status") | None => {
                    for row in models::status(cache.as_deref())
                        .as_array()
                        .into_iter()
                        .flatten()
                    {
                        println!("{row}");
                    }
                }
                Some("fetch") => {
                    let cache = need_cache()?;
                    let tags: Vec<String> = if words.len() > 1 {
                        words[1..].to_vec()
                    } else {
                        let mut t = settings.line_models.clone();
                        t.push(settings.math_model.clone());
                        t.extend(settings.math_prior.clone());
                        t
                    };
                    for tag in tags {
                        models::fetch(&cache, &tag)?;
                    }
                }
                Some("import") if words.len() >= 3 => {
                    let cache = need_cache()?;
                    let files: Vec<PathBuf> = args.files[2..].to_vec();
                    models::import(&cache, &words[1], &files)?;
                    match models::verify(&cache, &words[1]) {
                        Ok(_) => println!("{}: complete and verified", words[1]),
                        Err(e) => println!("{e}"),
                    }
                }
                _ => return Err(USAGE.into()),
            }
            Ok(ExitCode::SUCCESS)
        }
        "registry"
            if args
                .files
                .first()
                .is_some_and(|f| f.as_os_str() == "correct") =>
        {
            let [_, id] = args.files.as_slice() else {
                return Err(USAGE.into());
            };
            let value = args.input.as_deref().ok_or("--input METHOD is required")?;
            let config = Config::load(&path)?;
            let ctx = context(&config)?;
            let l = inkcommons_inbox::store::open(&ctx, &id.to_string_lossy())?;
            let by = args
                .by
                .clone()
                .or_else(|| std::env::var("USER").ok())
                .unwrap_or_else(|| "maintainer".into());
            let c = registry::correct_input(
                &ctx.private_root,
                &l,
                value,
                args.note.as_deref().unwrap_or_default(),
                &format!("{by} (cli)"),
            )?;
            // The words index shows the corrected value too.
            if l.capture.kind == inkcommons_inbox::capture::Kind::Words {
                inkcommons_inbox::ingest::refresh_words_index(&ctx)?;
            }
            println!(
                "{}",
                serde_json::json!({
                    "capture": c.capture, "field": c.field, "value": c.value,
                    "original": c.original, "at": c.at, "by": c.by,
                    "zip": "unchanged (byte-identical, manifest included)",
                })
            );
            Ok(ExitCode::SUCCESS)
        }
        "registry" if args.files.first().is_some_and(|f| f.as_os_str() == "route") => {
            let [_, id] = args.files.as_slice() else {
                return Err(USAGE.into());
            };
            let route = registry::Route::parse(args.route.as_deref().ok_or("--route is required")?)
                .ok_or("unknown --route")?;
            let config = Config::load(&path)?;
            let ctx = context(&config)?;
            let l = inkcommons_inbox::store::open(&ctx, &id.to_string_lossy())?;
            let request = registry::Request {
                route,
                split: args.split.clone(),
                samples: args
                    .samples
                    .as_deref()
                    .map(|s| s.split(',').map(|v| v.trim().to_string()).collect()),
                confirm_test: args.confirm_test,
                note: args.note.clone().unwrap_or_default(),
            };
            let by = args
                .by
                .clone()
                .or_else(|| std::env::var("USER").ok())
                .unwrap_or_else(|| "maintainer".into());
            let d = registry::decide(&ctx.private_root, &l, &request, &format!("{by} (cli)"))?;
            println!(
                "{}",
                serde_json::json!({
                    "capture": d.capture, "route": d.route.as_str(), "split": d.split,
                    "samples": d.samples.len(), "at": d.at, "by": d.by,
                })
            );
            Ok(ExitCode::SUCCESS)
        }
        "registry" => {
            if args
                .files
                .first()
                .map(|f| f.to_string_lossy().into_owned())
                .as_deref()
                != Some("list")
            {
                return Err(USAGE.into());
            }
            let route = match args.route.as_deref() {
                None => None,
                Some(r) => Some(registry::Route::parse(r).ok_or("unknown --route")?),
            };
            let config = Config::load(&path)?;
            let root = config.private_root()?;
            let r = registry::load(&root)?;
            let ctx = context(&config)?;
            // Train routes of samples whose text is a held-out test or dev
            // prompt, or of captures the dataset register bars from training
            // (both recorded before these guards), are never listed.
            // None: the whole capture is barred.
            let mut sealed_ids: std::collections::BTreeMap<String, Option<Vec<String>>> =
                std::collections::BTreeMap::new();
            let (mut left_out, mut barred) = (0, 0);
            // Training routes of captures whose writer withdrew training are left out.
            for ((capture, sha), samples) in registry::effective_for_training(&root, &r)? {
                for (sample, current) in samples {
                    if route.is_some_and(|want| want != current.route) {
                        continue;
                    }
                    if current.route == registry::Route::Train {
                        if !sealed_ids.contains_key(&capture) {
                            let l = inkcommons_inbox::store::open(&ctx, &capture).map_err(|e| {
                                format!("{capture}: routed to training but unreadable: {e}")
                            })?;
                            let ids = registry::register_refusal(&l).is_none().then(|| {
                                l.capture
                                    .samples
                                    .iter()
                                    .filter(|s| registry::sealed(s).is_some())
                                    .map(|s| s.id.clone())
                                    .collect()
                            });
                            sealed_ids.insert(capture.clone(), ids);
                        }
                        match &sealed_ids[&capture] {
                            None => {
                                barred += 1;
                                continue;
                            }
                            Some(ids) if ids.contains(&sample) => {
                                left_out += 1;
                                continue;
                            }
                            Some(_) => {}
                        }
                    }
                    println!(
                        "{}",
                        serde_json::json!({
                            "capture": capture, "zip_sha256": sha, "sample": sample,
                            "route": current.route.as_str(), "split": current.split,
                            "at": current.at, "by": current.by,
                        })
                    );
                }
            }
            if left_out > 0 {
                eprintln!(
                    "{left_out} training route(s) left out: texts of held-out test or dev prompts"
                );
            }
            if barred > 0 {
                eprintln!(
                    "{barred} training route(s) left out: the dataset register bars {} from training",
                    registry::WORDS_DATASET
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        "consent" => {
            let words: Vec<String> = args
                .files
                .iter()
                .map(|f| f.to_string_lossy().into_owned())
                .collect();
            let config = Config::load(&path)?;
            let ctx = context(&config)?;
            match words
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice()
            {
                ["add", sum] => {
                    let sender = consent::Sender::new(
                        args.from.as_deref(),
                        args.received.as_deref(),
                        args.subject.as_deref(),
                        args.notice.as_deref().or(config.notice.as_deref()),
                    )?;
                    let by = args
                        .by
                        .clone()
                        .or_else(|| std::env::var("USER").ok())
                        .unwrap_or_else(|| "maintainer".into());
                    let id = consent::record(&ctx, sum, &sender, &format!("{by} (cli)"))?;
                    println!("{}", serde_json::json!({"entry": id}));
                }
                ["notice", which, version] => {
                    let by = args
                        .by
                        .clone()
                        .or_else(|| std::env::var("USER").ok())
                        .unwrap_or_else(|| "maintainer".into());
                    let old = consent::set_notice(&ctx, which, version, &format!("{by} (cli)"))?;
                    println!(
                        "notice version {} -> {version}, recorded in the entry's history",
                        old.as_deref().unwrap_or("(none)")
                    );
                }
                ["terms"] => {
                    let by = args
                        .by
                        .clone()
                        .or_else(|| std::env::var("USER").ok())
                        .unwrap_or_else(|| "maintainer".into());
                    let today = args
                        .today
                        .clone()
                        .unwrap_or_else(|| inkcommons_inbox::util::now().0);
                    let o = consent::terms(&ctx, &today, args.confirm, &format!("{by} (cli)"))?;
                    print_outcome(&o, args.confirm);
                }
                ["restricted"] => {
                    for (place, sha) in consent::restricted(&ctx.private_root)? {
                        let capture = place.strip_prefix("captures/");
                        println!(
                            "{}",
                            serde_json::json!({"place": place, "capture": capture, "zip_sha256": sha})
                        );
                    }
                }
                _ => return Err(USAGE.into()),
            }
            Ok(ExitCode::SUCCESS)
        }
        "request" => {
            let mut words: Vec<String> = args
                .files
                .iter()
                .map(|f| f.to_string_lossy().into_owned())
                .collect();
            let address = match words.first() {
                Some(w) if w.contains('@') => Some(words.remove(0)),
                _ => None,
            };
            let sel = consent::Selector::new(
                address.as_deref(),
                args.date.as_deref(),
                args.subject.as_deref(),
                args.entry.as_deref(),
            )?;
            let config = Config::load(&path)?;
            let ctx = context(&config)?;
            let by = format!(
                "{} (cli)",
                args.by
                    .clone()
                    .or_else(|| std::env::var("USER").ok())
                    .unwrap_or_else(|| "maintainer".into())
            );
            let mut r = consent::load(&ctx.private_root)?;
            let found = consent::find(&r, &sel, config.register_key.as_deref());
            if found.is_empty() {
                return Err(
                    "no register entry matches: try the date received and subject, or \
                     inkinbox consent add for a ZIP filed without its sender"
                        .into(),
                );
            }
            match words
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice()
            {
                ["list"] => {
                    for l in consent::list(&ctx, &r, &found) {
                        println!("{l}");
                    }
                }
                ["export", out] => {
                    let n = consent::export(&ctx, &r, &found, std::path::Path::new(out))?;
                    println!("{n} files written to {out} (mode 600): the ZIPs, access.json and samples.tsv");
                }
                ["rename", name] if !args.anonymous => {
                    let o = consent::rename(&ctx, &mut r, &found, Some(name), args.confirm, &by)?;
                    print_outcome(&o, args.confirm);
                }
                ["rename"] if args.anonymous => {
                    let o = consent::rename(&ctx, &mut r, &found, None, args.confirm, &by)?;
                    print_outcome(&o, args.confirm);
                }
                ["restrict"] => {
                    let o = consent::restrict(&ctx, &mut r, &found, args.confirm, &by)?;
                    print_outcome(&o, args.confirm);
                }
                ["erase"] => {
                    let key = if args.confirm {
                        Some(config::ensure_register_key(&path)?)
                    } else {
                        config.register_key.clone()
                    };
                    let o = consent::erase(
                        &ctx,
                        &mut r,
                        &found,
                        &consent::EraseOptions {
                            confirm: args.confirm,
                            reason: args.reason.as_deref().unwrap_or("withdrawal"),
                            by: &by,
                            key: key.as_deref(),
                        },
                    )?;
                    print_outcome(&o, args.confirm);
                    if args.confirm && !o.complete {
                        return Ok(ExitCode::from(3));
                    }
                }
                _ => return Err(USAGE.into()),
            }
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    match main_inner() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// The outcome of a register command, for the terminal.
fn print_outcome(o: &consent::Outcome, confirm: bool) {
    for l in &o.done {
        println!("{l}");
    }
    if !o.leftovers.is_empty() {
        println!("Found after erasure (erase by hand, then run again):");
        for l in &o.leftovers {
            println!("  - {l}");
        }
    }
    if !o.manual.is_empty() {
        println!("Not done automatically:");
        for l in &o.manual {
            println!("  [ ] {l}");
        }
    }
    if !confirm {
        println!("Dry run: nothing changed. Run again with --confirm.");
    }
}

fn alignment_model(
    config: &Config,
    model: Option<&str>,
) -> Result<inkcommons_recognizer::CtcRecognizer, String> {
    let model = model.unwrap_or(inkcommons_inbox::graphometry::DEFAULT_MODEL);
    let cache = if model.contains('/') {
        None
    } else {
        Some(
            config
                .analysis
                .settings()?
                .model_cache
                .ok_or("set [analysis] model_cache, or pass --model DIR or --no-align")?,
        )
    };
    inkcommons_inbox::graphometry::alignment_model(cache.as_deref(), model)
}
