//! `inkinbox`: ingest capture ZIPs, or serve the private upload page.
use inkcommons_inbox::config::{self, Config};
use inkcommons_inbox::ingest::Context;
use inkcommons_inbox::server;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
usage:
  inkinbox ingest [--config FILE] ZIP...   check, classify and file ZIPs; one JSON report per line
  inkinbox serve [--config FILE] [--bind IP] [--port N] [--allow-any-address]
  inkinbox token [--config FILE] [--rotate]   create (or replace) the upload token, print where it is
  inkinbox show-token [--config FILE]         print the upload token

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
            let app = server::App::new(config.serve.clone(), ctx, token)?;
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
