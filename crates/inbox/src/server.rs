//! `inkinbox serve`: the private upload page. One thread, no outbound
//! network, no telemetry. Behind a reverse proxy with Authelia forward-auth
//! by default; token-only mode for direct use. See docs/data/ingest.md.
use crate::analysis::{self, Settings};
use crate::config::{AuthMode, Serve};
use crate::ingest::{self, Context};
use crate::raw;
use crate::registry::{self, Route};
use crate::store::{self, Loaded};
use crate::util::{self, Cidr};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::process::Child;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

const PAGE: &str = include_str!("../assets/index.html");
const SCRIPT: &str = include_str!("../assets/app.js");
/// Style statistics (profiles and populations), loaded after `app.js`.
const STATS_SCRIPT: &str = include_str!("../assets/stats.js");
const STYLE: &str = include_str!("../assets/app.css");
/// STIX Two Math (SIL OFL 1.1), vendored with its provenance and SHA-256 in
/// `assets/fonts/` (see `assets/fonts/README.md`).
pub const MATH_FONT: &[u8] = include_bytes!("../assets/fonts/STIXTwoMath-Regular.woff2");

/// Identity headers set by Authelia's forward-auth.
const IDENTITY: [&str; 4] = [
    "Remote-User",
    "Remote-Groups",
    "Remote-Email",
    "Remote-Name",
];
pub const TOKEN_HEADER: &str = "X-Ingest-Token";
pub const CSRF_HEADER: &str = "X-CSRF-Token";

/// Everything the server needs, fixed at start.
pub struct App {
    pub serve: Serve,
    pub trusted: Vec<Cidr>,
    pub base: String,
    pub ctx: Context,
    pub token: String,
    pub csrf: String,
    /// Validated `logout_url`, empty for no sign-out link.
    pub logout: String,
    /// Default notice version for new consent register entries (`notice`).
    pub notice: String,
    /// Analysis settings (`[analysis]`).
    pub analysis: Settings,
    /// Program and leading arguments that run `inkinbox analyse`; the capture
    /// id is appended. Empty: the page cannot start analyses.
    pub analyse_command: Vec<String>,
    /// Analysis processes started by this server, reaped when they end.
    pub jobs: Mutex<Vec<Child>>,
    /// The last capture read, so its page of ink is not read again per sample.
    pub cache: Mutex<Option<Arc<Loaded>>>,
    /// The maintainer's names (`own_names`). Kept for compatibility: previews of
    /// the maintainer's own ink have no text restriction.
    pub own_names: Vec<String>,
}

impl App {
    pub fn new(serve: Serve, ctx: Context, token: String) -> Result<Self, String> {
        if token.len() < 32 {
            return Err("the token is too short".into());
        }
        Ok(Self {
            trusted: serve.trusted()?,
            base: serve.base()?,
            logout: serve.logout()?,
            notice: String::new(),
            serve,
            ctx,
            token,
            csrf: util::random_hex(32).map_err(|e| e.to_string())?,
            analysis: Settings::default(),
            analyse_command: Vec::new(),
            jobs: Mutex::new(Vec::new()),
            cache: Mutex::new(None),
            own_names: Vec::new(),
        })
    }
}

/// A path prefix such as `/ingest` or `/a/b-c`: no `..`, no empty segment.
pub fn valid_prefix(p: &str) -> bool {
    p.starts_with('/')
        && p.len() <= 128
        && p[1..].split('/').all(|s| {
            !s.is_empty()
                && s != "."
                && s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
}

fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b':' | b'[' | b']'))
}

fn valid_user(u: &str) -> bool {
    (1..=64).contains(&u.len())
        && u.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'@'))
}

fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

fn h(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

/// Facts about one request, computed once.
struct Seen {
    trusted: bool,
    /// Scheme and host the browser used, if known.
    origin: Option<String>,
    /// Mount prefix, empty at the root.
    prefix: String,
}

fn seen(app: &App, req: &Request) -> Seen {
    let peer = req.remote_addr().map(|a| util::canonical(a.ip()));
    let trusted = peer.is_some_and(|ip: IpAddr| app.trusted.iter().any(|c| c.contains(ip)));
    // Forwarded headers count only from a trusted proxy.
    let forwarded = |name| if trusted { header(req, name) } else { None };
    let proto = forwarded("X-Forwarded-Proto").filter(|p| matches!(*p, "https" | "http"));
    let host = forwarded("X-Forwarded-Host").filter(|h| valid_host(h));
    let origin = match (proto, host) {
        (Some(p), Some(h)) => Some(format!("{p}://{h}")),
        _ => None,
    };
    let prefix = forwarded("X-Forwarded-Prefix")
        .map(|p| p.trim_end_matches('/'))
        .filter(|p| valid_prefix(p))
        .map(str::to_string)
        .unwrap_or_else(|| app.base.clone());
    Seen {
        trusted,
        origin,
        prefix,
    }
}

type Reply = Response<std::io::Cursor<Vec<u8>>>;

fn reply(status: u16, content_type: &str, body: Vec<u8>) -> Reply {
    Response::from_data(body)
        .with_status_code(status)
        .with_header(h("Content-Type", content_type))
        .with_header(h("Cache-Control", "no-store"))
        .with_header(h("X-Content-Type-Options", "nosniff"))
        .with_header(h("Referrer-Policy", "no-referrer"))
        .with_header(h("X-Frame-Options", "DENY"))
        .with_header(h(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; \
             img-src 'self'; font-src 'self'; base-uri 'self'; form-action 'none'; frame-ancestors 'none'",
        ))
}

fn json_reply(status: u16, value: &Value) -> Reply {
    reply(status, "application/json", value.to_string().into_bytes())
}

fn error(status: u16, message: &str) -> Reply {
    json_reply(status, &json!({"error": message}))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Who is asking, or why not.
fn authenticate(app: &App, req: &Request, seen: &Seen) -> Result<String, (u16, &'static str)> {
    let token_ok = header(req, TOKEN_HEADER).is_some_and(|t| util::same_secret(t, &app.token));
    let proxy_user = if seen.trusted {
        header(req, "Remote-User").filter(|u| valid_user(u))
    } else {
        None
    };
    match app.serve.auth {
        AuthMode::Token => {
            if !token_ok {
                return Err((401, "token required"));
            }
            Ok(proxy_user.unwrap_or("token").to_string())
        }
        AuthMode::Proxy => {
            if !seen.trusted {
                return Err((403, "proxy mode: request not from a trusted proxy"));
            }
            let user = proxy_user.ok_or((401, "no authenticated user from the proxy"))?;
            let groups: Vec<&str> = header(req, "Remote-Groups")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .collect();
            let lists = &app.serve;
            if !(lists.allowed_users.is_empty() && lists.allowed_groups.is_empty())
                && !lists.allowed_users.iter().any(|u| u == user)
                && !lists
                    .allowed_groups
                    .iter()
                    .any(|g| groups.contains(&g.as_str()))
            {
                return Err((403, "user not allowed"));
            }
            if app.serve.require_token && !token_ok {
                return Err((401, "token required"));
            }
            Ok(user.to_string())
        }
    }
}

/// Same-origin check of a state-changing request, plus the CSRF token.
fn same_origin(app: &App, req: &Request, seen: &Seen) -> Result<(), &'static str> {
    let csrf_ok = header(req, CSRF_HEADER).is_some_and(|t| util::same_secret(t, &app.csrf));
    if !csrf_ok {
        return Err("missing or wrong CSRF token");
    }
    if header(req, "Sec-Fetch-Site").is_some_and(|s| s != "same-origin") {
        return Err("cross-site request");
    }
    let origin = header(req, "Origin").ok_or("Origin header missing")?;
    let mut expected = Vec::new();
    if let Some(o) = &seen.origin {
        expected.push(o.clone());
    }
    if !app.serve.public_origin.is_empty() {
        expected.push(app.serve.public_origin.trim_end_matches('/').to_string());
    }
    if seen.origin.is_none() {
        if let Some(host) = header(req, "Host").filter(|h| valid_host(h)) {
            expected.push(format!("http://{host}"));
            expected.push(format!("https://{host}"));
        }
    }
    if expected.iter().any(|e| e == origin) {
        Ok(())
    } else {
        Err("Origin is not this site")
    }
}

fn page(app: &App, seen: &Seen) -> Reply {
    let base = match &seen.origin {
        Some(o) => format!("{o}{}/", seen.prefix),
        None => format!("{}/", seen.prefix),
    };
    let html = PAGE
        .replace("{{BASE}}", &escape(&base))
        .replace("{{LOGOUT}}", &escape(&app.logout));
    reply(200, "text/html; charset=utf-8", html.into_bytes())
}

/// Percent-decode the `name` query parameter.
fn query_name(url: &str) -> String {
    query(url, "name")
}

/// Percent-decode one query parameter, empty if absent. At most 256 bytes.
fn query(url: &str, key: &str) -> String {
    let query = url.split_once('?').map(|(_, q)| q).unwrap_or_default();
    let raw = query
        .split('&')
        .find_map(|kv| kv.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
        .unwrap_or_default();
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() && out.len() < 256 {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Stream the body to a private temporary file, then ingest it.
fn upload(app: &App, req: &mut Request, user: &str) -> Reply {
    let max = app.serve.max_upload_mib.min(1024) * 1024 * 1024;
    if !header(req, "Content-Type").is_some_and(|t| t.starts_with("application/zip")) {
        return error(415, "send the ZIP with Content-Type: application/zip");
    }
    let Some(length) = req.body_length() else {
        return error(411, "Content-Length required");
    };
    if length as u64 > max {
        return error(413, "upload too large");
    }
    let name = query_name(req.url());
    let tmp = app.ctx.tmp().join(format!(
        "upload-{}.zip",
        util::random_hex(12).unwrap_or_default()
    ));
    let written = (|| -> Result<u64, String> {
        app.ctx.prepare()?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode_600()
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        std::io::copy(&mut req.as_reader().take(max + 1), &mut file).map_err(|e| e.to_string())
    })();
    let report = match written {
        Ok(n) if n > max => Err(error(413, "upload too large")),
        Ok(n) if n != length as u64 => Err(error(400, "upload truncated")),
        Ok(_) => Ok(ingest::ingest_file(&app.ctx, &tmp, &name, user)),
        Err(e) => Err(error(500, &e)),
    };
    let _ = fs::remove_file(&tmp);
    match report {
        Ok(r) => json_reply(200, &r),
        Err(reply) => reply,
    }
}

// ---------------------------------------------------------------------------
// Captures: list, detail, ink, analysis and routing.

const CAPTURES_PER_PAGE: usize = 20;
const SAMPLES_PER_PAGE: usize = 24;
const MAX_JSON_BODY: usize = 64 * 1024;

fn page_number(url: &str) -> usize {
    query(url, "page").parse::<usize>().unwrap_or(1).max(1)
}

/// Read a capture by id, from the one-entry cache when it is the same one.
/// The error carries the HTTP status: 400 for a malformed id, 404 for an
/// unknown one, 422 for a folder that does not hold a readable capture.
fn load(app: &App, id: &str) -> Result<Arc<Loaded>, (u16, String)> {
    if !store::valid_id(id) {
        return Err((400, "invalid capture id".into()));
    }
    store::resolve(&app.ctx, id).map_err(|e| (404, e))?;
    let mut cache = app.cache.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(l) = cache.as_ref().filter(|l| l.id == id) {
        return Ok(l.clone());
    }
    let l = Arc::new(store::open(&app.ctx, id).map_err(|e| (422, e))?);
    *cache = Some(l.clone());
    Ok(l)
}

fn captures(app: &App, url: &str) -> Reply {
    let sort = query(url, "sort");
    let sort = if crate::dates::SORTS.contains(&sort.as_str()) {
        sort
    } else {
        "received".to_string()
    };
    let descending = query(url, "order") != "asc";
    let rows = store::list(&app.ctx, &sort, descending);
    let pages = rows.len().div_ceil(CAPTURES_PER_PAGE).max(1);
    let page = page_number(url).min(pages);
    let slice: Vec<&Value> = rows
        .iter()
        .skip((page - 1) * CAPTURES_PER_PAGE)
        .take(CAPTURES_PER_PAGE)
        .collect();
    json_reply(
        200,
        &json!({"total": rows.len(), "page": page, "pages": pages, "captures": slice,
                "sort": sort, "order": if descending { "desc" } else { "asc" }}),
    )
}

/// What the maintainer may do with a capture, from the contributor's uses
/// and the prompt list. The server checks the same rules on every decision.
fn allowed(l: &Loaded) -> Value {
    let c = &l.capture;
    let sealed: Vec<&str> = c
        .samples
        .iter()
        .filter(|s| registry::sealed(s).is_some())
        .map(|s| s.id.as_str())
        .collect();
    let train_reason = if !c.training {
        Some("the contributor did not allow training".to_string())
    } else if let Some(why) = registry::register_refusal(l) {
        Some(why)
    } else if registry::reserved(c).is_some() {
        Some("reserved test or dev prompt list".to_string())
    } else if !c.samples.is_empty() && sealed.len() == c.samples.len() {
        Some("texts of held-out test or dev prompts: evaluation only".to_string())
    } else {
        None
    };
    json!({
        "eval": c.evaluation,
        "eval_reason": if c.evaluation { None } else { Some("the contributor did not allow evaluation") },
        "splits": registry::eval_splits(c),
        "train": train_reason.is_none(),
        "train_reason": train_reason,
        // Samples whose text is a held-out test or dev prompt: never training.
        "sealed": sealed,
    })
}

/// Why a final test list is never analysed from the page.
const TEST_LIST_BLOCKED: &str =
    "final test list (math-v1, math-v3, or math-v4, math-v5 or math-v6 test prompts, or multi-line test prompts): it is read once only, \
     for the final report, by the training agent; it is never analysed from this page";

/// Why the M8.18d dev list is never analysed from the page.
const READ_ONCE_DEV_BLOCKED: &str =
    "M8.18d dev list (math-v7): it is read once only, after training, by the training agent's selection; \
     it is never analysed from this page";

/// Why a capture is never analysed from the page, if it is not.
fn blocked_reason(c: &crate::capture::Capture) -> Option<&'static str> {
    if registry::test_list(c) && !registry::diagnostic(c) {
        Some(TEST_LIST_BLOCKED)
    } else if registry::read_once_dev(c) {
        Some(READ_ONCE_DEV_BLOCKED)
    } else {
        None
    }
}

/// A final test list or the M8.18d dev list, never analysed from the page.
/// The diagnostic list is analysed on its dev samples only.
fn blocked(c: &crate::capture::Capture) -> bool {
    blocked_reason(c).is_some()
}

fn analysis_view(app: &App, l: &Loaded) -> Value {
    let status = analysis::status(&l.analysis_dir);
    let models_ready = app.analysis.bundles(l.capture.kind);
    let mut view = json!({
        "status": status,
        "models": app.analysis.labels(l.capture.kind),
        "ready": models_ready.is_ok(),
        "problem": models_ready.err(),
        "enabled": !app.analyse_command.is_empty() && !blocked(&l.capture),
        "blocked": blocked_reason(&l.capture),
        "read_once_dev": registry::read_once_dev(&l.capture),
        "diagnostic": registry::diagnostic(&l.capture),
    });
    if blocked(&l.capture) {
        // Nothing from a reading of the test list reaches the page.
        return view;
    }
    if let Some(r) = analysis::results(&l.analysis_dir) {
        view["current"] = json!(analysis::current(&r, l, &app.analysis));
        view["finished"] = r["finished"].clone();
        view["metric"] = r["metric"].clone();
        view["aggregates"] = r["aggregates"].clone();
        view["result_models"] = r["models"].clone();
    }
    view
}

fn capture_page(app: &App, url: &str) -> Reply {
    let l = match load(app, &query(url, "id")) {
        Ok(l) => l,
        Err((s, m)) => return error(s, &m),
    };
    let registry = match registry::load(&app.ctx.private_root) {
        Ok(r) => r,
        Err(e) => return error(500, &e),
    };
    let routes = registry::routes(&registry, &l);
    let test_list = blocked(&l.capture);
    let diagnostic = registry::diagnostic(&l.capture);
    let results = analysis::results(&l.analysis_dir)
        .filter(|r| r["zip_sha256"] == l.sha256.as_str() && !test_list);
    let math = l.capture.kind == crate::capture::Kind::Math;
    let all = &l.capture.samples;
    let pages = all.len().div_ceil(SAMPLES_PER_PAGE).max(1);
    let page = page_number(url).min(pages);
    let samples: Vec<Value> = all
        .iter()
        .skip((page - 1) * SAMPLES_PER_PAGE)
        .take(SAMPLES_PER_PAGE)
        .map(|s| {
            let mut v = store::sample(&l, s);
            v["route"] = json!(routes.get(&s.id));
            v["analysis"] = results
                .as_ref()
                .map(|r| r["samples"][s.id.as_str()]["models"].clone())
                .unwrap_or(Value::Null);
            if math {
                // Model readings of formulas as MathML too.
                if let Some(models) = v["analysis"].as_object_mut() {
                    for r in models.values_mut() {
                        if let Some(top) = r["top"].as_str().map(String::from) {
                            r["math"] = crate::formula::view(&top, None);
                        }
                    }
                }
            }
            if test_list || (diagnostic && s.split == Some("test")) {
                // The final test list, or a test sample of the diagnostic
                // list: the ink and the references only.
                v["analysis"] = Value::Null;
                v["reading"] = Value::Null;
                v["adapted_reading"] = Value::Null;
            }
            v["segmentation"] = results
                .as_ref()
                .map(|r| r["samples"][s.id.as_str()]["segmentation"].clone())
                .unwrap_or(Value::Null);
            v
        })
        .collect();
    let mut counts = std::collections::BTreeMap::<String, u64>::new();
    for c in routes.values() {
        let key = match &c.split {
            Some(split) => format!("eval:{split}"),
            None => c.route.as_str().to_string(),
        };
        *counts.entry(key).or_default() += 1;
    }
    let log = ingest::read_log(&app.ctx);
    let sender = crate::consent::load(&app.ctx.private_root)
        .ok()
        .and_then(|register| crate::consent::sender_slot(&l, &log, &register));
    json_reply(
        200,
        &json!({
            "meta": store::corrected_meta(&l, &registry), "page": page, "pages": pages, "per_page": SAMPLES_PER_PAGE,
            "dates": crate::dates::of(&l, &crate::dates::received_index(&log), &registry),
            "sender": sender,
            "samples": samples, "routes": counts, "allowed": allowed(&l),
            "analysis": analysis_view(app, &l), "reads_test": reads_test(app, &l),
        }),
    )
}

fn ink(app: &App, url: &str) -> Reply {
    let sample = query(url, "sample");
    if !store::valid_sample(&sample) {
        return error(400, "invalid sample id");
    }
    let l = match load(app, &query(url, "id")) {
        Ok(l) => l,
        Err((s, m)) => return error(s, &m),
    };
    if !l.capture.samples.iter().any(|s| s.id == sample) {
        return error(404, "no such sample");
    }
    match l.ink(&sample) {
        Ok(ink) if query(url, "format") == "json" => reply(
            200,
            "application/json",
            store::ink_json(&ink).to_string().into_bytes(),
        ),
        Ok(ink) => reply(200, "image/svg+xml", store::svg(&ink).into_bytes()),
        Err(e) => error(422, &e),
    }
}

/// True if the capture is, or holds samples routed to, a test split.
fn reads_test(app: &App, l: &Loaded) -> bool {
    registry::test_list(&l.capture)
        || registry::load(&app.ctx.private_root)
            .map(|r| {
                registry::routes(&r, l)
                    .values()
                    .any(|c| c.split.as_deref() == Some("test"))
            })
            .unwrap_or(true)
}

fn reap(app: &App) {
    let mut jobs = app.jobs.lock().unwrap_or_else(|p| p.into_inner());
    jobs.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
}

fn start_analysis(app: &App, url: &str) -> Reply {
    let l = match load(app, &query(url, "id")) {
        Ok(l) => l,
        Err((s, m)) => return error(s, &m),
    };
    // A final test list (or the M8.18d dev list) is never analysed from the
    // page, confirmed or not.
    if let Some(reason) = blocked_reason(&l.capture) {
        return error(403, reason);
    }
    if app.analyse_command.is_empty() {
        return error(503, "analysis is not set up in this server");
    }
    if let Err(e) = app.analysis.bundles(l.capture.kind) {
        return error(409, &e);
    }
    // The diagnostic list's analysis leaves its test samples out.
    if reads_test(app, &l) && !registry::diagnostic(&l.capture) && query(url, "confirm_test") != "1"
    {
        return error(
            409,
            "this capture holds test split samples, which are read once only: confirm to analyse it",
        );
    }
    match analysis::start(&l.analysis_dir, &l.id, &app.analyse_command) {
        Ok(child) => {
            app.jobs
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(child);
            json_reply(202, &json!({"status": analysis::status(&l.analysis_dir)}))
        }
        Err(e) => error(409, &e),
    }
}

fn analysis_status(app: &App, url: &str) -> Reply {
    match load(app, &query(url, "id")) {
        Ok(l) => json_reply(200, &analysis_view(app, &l)),
        Err((s, m)) => error(s, &m),
    }
}

/// Read a small JSON body.
fn json_body(req: &mut Request) -> Result<Value, (u16, &'static str)> {
    json_body_max(req, MAX_JSON_BODY)
}

fn json_body_max(req: &mut Request, max: usize) -> Result<Value, (u16, &'static str)> {
    if !header(req, "Content-Type").is_some_and(|t| t.starts_with("application/json")) {
        return Err((415, "send JSON with Content-Type: application/json"));
    }
    let length = req.body_length().ok_or((411, "Content-Length required"))?;
    if length > max {
        return Err((413, "body too large"));
    }
    let mut body = Vec::new();
    req.as_reader()
        .take(max as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| (400, "could not read the body"))?;
    if body.len() > max {
        return Err((413, "body too large"));
    }
    serde_json::from_slice(&body).map_err(|_| (400, "invalid JSON"))
}

/// A raw InkML upload: `{name, inkml}` to check it and get the form's
/// suggestions, plus `form` to file it (see [`crate::raw`]).
fn raw_inkml(app: &App, req: &mut Request, user: &str, file: bool) -> Reply {
    // JSON escaping can at most double the InkML.
    let body = match json_body_max(req, 2 * raw::MAX_BYTES + MAX_JSON_BODY) {
        Ok(b) => b,
        Err((s, m)) => return error(s, m),
    };
    let allowed: &[&str] = if file {
        &["name", "inkml", "form"]
    } else {
        &["name", "inkml"]
    };
    if !body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str())))
    {
        return error(400, "unexpected fields");
    }
    let name = body["name"].as_str().unwrap_or_default();
    let Some(inkml) = body["inkml"].as_str() else {
        return error(400, "inkml must be the file's text");
    };
    if inkml.len() > raw::MAX_BYTES {
        return error(413, "InkML too large");
    }
    if !file {
        return match raw::check(inkml.as_bytes()) {
            Ok(c) => {
                let mut v = c.summary();
                v["name"] = json!(raw::stored_name(name));
                json_reply(200, &v)
            }
            Err(e) => error(422, &e),
        };
    }
    let form = match raw::form(&body["form"]) {
        Ok(f) => f,
        Err(e) => return error(400, &e),
    };
    let report = raw::file(&app.ctx, name, inkml.as_bytes(), &form, user);
    let status = if report["status"] == "accepted" {
        200
    } else {
        422
    };
    json_reply(status, &report)
}

/// A late address is bound to the exact capture viewed by the operator.
/// Do not echo the address, even on validation or storage errors.
fn capture_sender(app: &App, req: &mut Request, user: &str) -> Reply {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct RequestBody {
        id: String,
        sha256: String,
        from: String,
    }
    let body = match json_body(req) {
        Ok(v) => v,
        Err((s, m)) => return error(s, m),
    };
    let Ok(body) = serde_json::from_value::<RequestBody>(body) else {
        return error(400, "expected id, sha256 and from");
    };
    let Ok(address) = crate::consent::normalise_address(&body.from) else {
        return error(400, "invalid sender address");
    };
    // Bypass the read cache, which may predate an erasure or replacement.
    let Ok(l) = store::open(&app.ctx, &body.id) else {
        return error(409, "capture unavailable");
    };
    if l.sha256 != body.sha256 || crate::consent::add_sender(&app.ctx, &l, address, user).is_err() {
        return error(
            409,
            "could not add sender, reload the capture and check the register",
        );
    }
    json_reply(200, &json!({"recorded":true}))
}

/// Record the sender of a ZIP just uploaded in the private consent register:
/// `{sha256, from, received, subject, notice}` (notice defaults to the
/// configuration's), in the body so that no proxy log
/// holds them. The reply never repeats them.
fn consent_entry(app: &App, req: &mut Request, user: &str) -> Reply {
    let body = match json_body(req) {
        Ok(b) => b,
        Err((s, m)) => return error(s, m),
    };
    let allowed_keys = ["sha256", "from", "received", "subject", "notice"];
    if !body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| allowed_keys.contains(&k.as_str())))
    {
        return error(400, "unexpected fields");
    }
    let sender = match crate::consent::Sender::new(
        body["from"].as_str(),
        body["received"].as_str(),
        body["subject"].as_str(),
        body["notice"]
            .as_str()
            .filter(|n| !n.trim().is_empty())
            .or(Some(app.notice.as_str())),
    ) {
        Ok(s) => s,
        Err(_) => return error(400, "invalid sender details"),
    };
    match crate::consent::record(
        &app.ctx,
        body["sha256"].as_str().unwrap_or_default(),
        &sender,
        user,
    ) {
        Ok(id) => json_reply(200, &json!({"entry": id})),
        Err(e) => error(422, &e),
    }
}

fn route(app: &App, req: &mut Request, user: &str) -> Reply {
    let body = match json_body(req) {
        Ok(b) => b,
        Err((s, m)) => return error(s, m),
    };
    let allowed_keys = ["id", "samples", "route", "split", "confirm_test", "note"];
    if !body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| allowed_keys.contains(&k.as_str())))
    {
        return error(400, "unexpected fields");
    }
    let l = match load(app, body["id"].as_str().unwrap_or_default()) {
        Ok(l) => l,
        Err((s, m)) => return error(s, &m),
    };
    let Some(route) = body["route"].as_str().and_then(Route::parse) else {
        return error(400, "route must be eval, train, exclude or clear");
    };
    let samples = match &body["samples"] {
        Value::Null => None,
        Value::Array(a) if a.iter().all(Value::is_string) => Some(
            a.iter()
                .map(|s| s.as_str().unwrap_or_default().to_string())
                .collect(),
        ),
        _ => return error(400, "samples must be a list of sample ids"),
    };
    let request = registry::Request {
        route,
        split: body["split"].as_str().map(String::from),
        samples,
        confirm_test: body["confirm_test"] == true,
        note: body["note"].as_str().unwrap_or_default().to_string(),
    };
    match registry::decide(&app.ctx.private_root, &l, &request, user) {
        Ok(d) => json_reply(200, &json!({"decision": d})),
        Err(e)
            if e.contains("did not allow")
                || e.contains("reserved")
                || e.starts_with("not for training") =>
        {
            error(403, &e)
        }
        Err(e) => error(400, &e),
    }
}

trait Mode600 {
    fn mode_600(&mut self) -> &mut Self;
}

impl Mode600 for fs::OpenOptions {
    fn mode_600(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.mode(0o600)
    }
}

// ---------------------------------------------------------------------------
// Style profiles (ADR 0043): backend only, one writer at a time. The page shows
// a stored profile and downloads it; nothing is published or sent elsewhere.

fn style_root(app: &App) -> &std::path::Path {
    app.ctx.private_root.as_path()
}

fn stored_profile(app: &App, id: &str) -> Result<Option<Value>, Reply> {
    let root = style_root(app);
    let path =
        crate::graphometry::stored(root, id).ok_or_else(|| error(400, "invalid writer id"))?;
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| error(500, "unreadable stored profile")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(error(500, "unreadable stored profile")),
    }
}

/// The writer's profile, if it may have one. Refusals are 403 with the reason.
fn allowed_profile(app: &App, url: &str) -> Result<(String, Value), Reply> {
    let id = query(url, "writer");
    let root = style_root(app);
    crate::graphometry::selection(&app.ctx, root, &id).map_err(|m| error(403, &m))?;
    match stored_profile(app, &id)? {
        Some(p) => Ok((id, p)),
        None => Err(error(404, "no profile computed yet for this writer")),
    }
}

fn style_writers(app: &App) -> Reply {
    let root = style_root(app);
    let writers = match crate::graphometry::writers(&app.ctx, root) {
        Ok(w) => w,
        Err(e) => return error(500, &e),
    };
    let rows: Vec<Value> = writers
        .iter()
        .map(|w| {
            let profile = stored_profile(app, &w.id).ok().flatten().map(|p| {
                json!({
                    "created": p["created"], "samples": p["input"]["samples"],
                    "alignment": p["input"]["alignment"],
                    "current": crate::population::current_definitions(&p),
                })
            });
            json!({
                "id": w.id, "own": w.own, "entries": w.entries, "captures": w.captures.len(),
                "refusal": w.refusal, "protected": w.protected, "profile": profile,
            })
        })
        .collect();
    json_reply(200, &json!({ "writers": rows }))
}

fn style_compute(app: &App, url: &str) -> Reply {
    let id = query(url, "writer");
    let root = style_root(app);
    let Some(path) = crate::graphometry::stored(root, &id) else {
        return error(400, "invalid writer id");
    };
    let sel = match crate::graphometry::selection(&app.ctx, root, &id) {
        Ok(s) => s,
        Err(m) => return error(403, &m),
    };
    // Without the pinned line model the profile is built without letters.
    let model = crate::graphometry::alignment_model(
        app.analysis.model_cache.as_deref(),
        crate::graphometry::DEFAULT_MODEL,
    );
    let (date, _) = util::now();
    let month: String = date.chars().take(7).collect();
    let (profile, mut summary) =
        match crate::graphometry::compute(&app.ctx, root, &sel, model.as_ref().ok(), &month) {
            Ok(r) => r,
            Err(m) => return error(422, &m),
        };
    if let Err(e) = &model {
        summary["alignment_unavailable"] = json!(e);
    }
    let bytes = match serde_json::to_vec_pretty(&profile) {
        Ok(b) => b,
        Err(e) => return error(500, &e.to_string()),
    };
    // The private root was checked to be outside any Git working tree when
    // the configuration was read (`Config::private_root`).
    if let Err(e) = crate::graphometry::write_private(&path, &bytes, true) {
        return error(500, &e);
    }
    json_reply(200, &json!({ "summary": summary }))
}

/// A test preview in the writer's style, held in memory only, next to one of
/// the writer's training samples. Signatures and names are refused.
fn style_generate(app: &App, req: &mut Request) -> Reply {
    let body = match json_body(req) {
        Ok(b) => b,
        Err((s, m)) => return error(s, m),
    };
    let id = body["writer"].as_str().unwrap_or_default();
    let text = body["text"].as_str().unwrap_or_default().trim();
    let seed = body["seed"].as_u64().unwrap_or(1);
    // Characters per line that fit the page's preview box.
    let width = body["width"]
        .as_u64()
        .map_or(crate::style_generate::LINE_WIDTH, |w| {
            (w as usize).clamp(
                crate::style_generate::MIN_LINE_WIDTH,
                crate::style_generate::ENGINE_MAX,
            )
        });
    let root = style_root(app);
    let w = match crate::graphometry::allowed(&app.ctx, root, id) {
        Ok(w) => w,
        Err(m) => return error(403, &m),
    };
    let profile = match stored_profile(app, id) {
        Ok(Some(p)) => p,
        Ok(None) => return error(404, "no profile computed yet for this writer"),
        Err(r) => return r,
    };
    if body["same_text"].as_bool() == Some(true) {
        return style_same_text(app, &w, &profile, &body, seed);
    }
    if text.is_empty() {
        return error(422, "empty text");
    }
    // No text restriction, except for writers measured under notice 1.2,
    // which promised that their names and signatures are never generated.
    if w.protected {
        if let Some(why) = crate::style_generate::refusal(text, &w.names) {
            return error(422, &why);
        }
    }
    let fitted = crate::style_generate::fit(&profile);
    let reader = crate::style_generate::reader(app.analysis.model_cache.as_deref());
    let preview = match crate::style_generate::generate_with(
        &fitted,
        text,
        seed,
        width,
        Some(&profile),
        reader.as_deref(),
    ) {
        Ok(p) => p,
        Err(m) => return error(422, &m),
    };
    let real = crate::graphometry::collect(&app.ctx, root, &w.selection())
        .ok()
        .filter(|c| !c.samples.is_empty())
        .map(|c| {
            let (capture, sample) = &c.samples[(seed as usize) % c.samples.len()].source;
            json!({ "capture": capture, "sample": sample })
        });
    json_reply(200, &json!({ "preview": preview, "real": real }))
}

/// The text of one of the writer's training samples, generated in the
/// writer's style next to the sample, with their comparison. `sample` picks
/// the sample (modulo their number), so the page can step through them.
fn style_same_text(
    app: &App,
    w: &crate::graphometry::Writer,
    profile: &Value,
    body: &Value,
    seed: u64,
) -> Reply {
    let root = style_root(app);
    let collected = match crate::graphometry::collect(&app.ctx, root, &w.selection()) {
        Ok(c) => c,
        Err(m) => return error(422, &m),
    };
    let samples: Vec<&crate::graphometry::Owned> = collected
        .samples
        .iter()
        .filter(|s| !s.text.trim().is_empty())
        .collect();
    if samples.is_empty() {
        return error(404, "no training sample with a text for this writer");
    }
    let index = (body["sample"].as_u64().unwrap_or(0) as usize) % samples.len();
    let sample = samples[index];
    if w.protected {
        if let Some(why) = crate::style_generate::refusal(&sample.text, &w.names) {
            return error(422, &why);
        }
    }
    // The sample's letters, aligned as for the profile.
    let cache = app.analysis.model_cache.as_deref();
    let letters = crate::style_generate::model(cache, crate::graphometry::DEFAULT_MODEL)
        .and_then(|m| {
            inkcommons_graphometry::align::align(&m, &sample.ink, &sample.text, Default::default())
                .ok()
        })
        .map(|a| a.letters);
    let fitted = crate::style_generate::fit(profile);
    let reader = crate::style_generate::reader(cache);
    let preview = match crate::style_generate::same_text(
        &fitted,
        &sample.ink,
        letters.as_deref(),
        &sample.text,
        seed,
        Some(profile),
        reader.as_deref(),
    ) {
        Ok(p) => p,
        Err(m) => return error(422, &m),
    };
    let (capture, id) = &sample.source;
    json_reply(
        200,
        &json!({
            "preview": preview,
            "real": { "capture": capture, "sample": id, "text": sample.text,
                      "index": index, "count": samples.len() },
        }),
    )
}

/// The stored profile of an allowed writer, for the page to draw and save.
fn style_profile(app: &App, url: &str) -> Reply {
    match allowed_profile(app, url) {
        Ok((_, mut profile)) => {
            // For the page only: the stored file is unchanged.
            let current = crate::population::current_definitions(&profile);
            profile["definitions_current"] = json!(current);
            json_reply(200, &profile)
        }
        Err(r) => r,
    }
}

// ---------------------------------------------------------------------------
// Style populations (ADR 0043, 3.11): a set of allowed writers pooled in
// memory from their stored profiles. Nothing is written on the server; the
// export is a download for the maintainer, from 5 writers only.

/// Most writers in one population request.
const MAX_POPULATION: usize = 500;

/// The stored profiles of the requested writers, each through the style gate.
fn population_profiles(app: &App, ids: &Value) -> Result<(Vec<String>, Vec<Value>), Reply> {
    let ids: Vec<String> = match ids.as_array() {
        Some(a) if a.iter().all(Value::is_string) => {
            let mut seen = std::collections::BTreeSet::new();
            a.iter()
                .filter_map(Value::as_str)
                .filter(|id| seen.insert(id.to_string()))
                .map(str::to_string)
                .collect()
        }
        _ => return Err(error(400, "writers must be a list of writer ids")),
    };
    if ids.len() < 2 || ids.len() > MAX_POPULATION {
        return Err(error(
            422,
            &format!("a population needs 2 to {MAX_POPULATION} writers"),
        ));
    }
    let root = style_root(app);
    let writers = crate::graphometry::writers(&app.ctx, root).map_err(|e| error(500, &e))?;
    let mut profiles = Vec::new();
    for id in &ids {
        let Some(w) = writers.iter().find(|w| &w.id == id) else {
            return Err(error(403, &format!("writer {id}: unknown writer")));
        };
        if let Some(r) = &w.refusal {
            return Err(error(403, &format!("writer {id}: no style profile: {r}")));
        }
        match stored_profile(app, id)? {
            Some(p) => profiles.push(p),
            None => return Err(error(422, &format!("writer {id}: no profile computed yet"))),
        }
    }
    Ok((ids, profiles))
}

fn pooled(app: &App, body: &Value) -> Result<(Vec<String>, crate::population::Pooled), Reply> {
    let (ids, profiles) = population_profiles(app, &body["writers"])?;
    let (date, _) = util::now();
    let month: String = date.chars().take(7).collect();
    let refs: Vec<&Value> = profiles.iter().collect();
    let pooled = crate::population::pool(&refs, &month).map_err(|m| error(422, &m))?;
    Ok((ids, pooled))
}

/// The population of a set of writers, to view, with one writer compared
/// against it when `compare` names an allowed writer with a profile.
fn style_population(app: &App, req: &mut Request) -> Reply {
    let body = match json_body(req) {
        Ok(b) => b,
        Err((s, m)) => return error(s, m),
    };
    let (ids, pooled) = match pooled(app, &body) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let comparison = match body["compare"].as_str().filter(|c| !c.is_empty()) {
        None => Value::Null,
        Some(id) => {
            let root = style_root(app);
            if let Err(m) = crate::graphometry::allowed(&app.ctx, root, id) {
                return error(403, &m);
            }
            match stored_profile(app, id) {
                Ok(Some(p)) if !crate::population::current_definitions(&p) => {
                    return error(
                        422,
                        &format!(
                            "writer {id}: profile measured with older definitions: recompute it"
                        ),
                    )
                }
                Ok(Some(p)) => json!({
                    "writer": id, "in_set": ids.iter().any(|i| i == id),
                    "values": crate::population::compare(&pooled, &p),
                }),
                Ok(None) => return error(422, &format!("writer {id}: no profile computed yet")),
                Err(r) => return r,
            }
        }
    };
    let n = ids.len();
    json_reply(
        200,
        &json!({
            "writers": ids, "min_writers": crate::population::MIN_WRITERS,
            "exportable": n >= crate::population::MIN_WRITERS,
            "profile": pooled.profile, "contributors": pooled.writers, "comparison": comparison,
        }),
    )
}

/// The population as a file, only from 5 writers. The server keeps nothing.
fn style_population_export(app: &App, req: &mut Request) -> Reply {
    let body = match json_body(req) {
        Ok(b) => b,
        Err((s, m)) => return error(s, m),
    };
    let (_, pooled) = match pooled(app, &body) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match crate::population::export(&pooled) {
        Ok(v) => json_reply(200, &v).with_header(h(
            "Content-Disposition",
            "attachment; filename=\"style-population.json\"",
        )),
        Err(m) => error(403, &m),
    }
}

/// Answer one request.
pub fn handle(app: &App, req: &mut Request) -> Reply {
    let seen = seen(app, req);
    // Identity headers are only meaningful from the proxy that sets them.
    if !seen.trusted && IDENTITY.iter().any(|n| header(req, n).is_some()) {
        // Logged so a proxy outside `trusted_proxies` is easy to diagnose.
        eprintln!(
            "inkinbox: 403 identity headers from untrusted peer {:?}",
            req.remote_addr().map(|a| util::canonical(a.ip()))
        );
        return error(403, "identity headers from an untrusted address");
    }
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or_default();
    // A proxy that keeps the prefix: strip the configured base path.
    let path = match path.strip_prefix(app.base.as_str()) {
        Some(rest) if !app.base.is_empty() && (rest.is_empty() || rest.starts_with('/')) => rest,
        _ => path,
    };
    match (req.method(), path) {
        (Method::Get, "") => {
            let target = format!(
                "{}{}/",
                seen.origin.clone().unwrap_or_default(),
                seen.prefix
            );
            reply(308, "text/plain", Vec::new()).with_header(h("Location", &target))
        }
        (Method::Get, "/" | "/index.html") => page(app, &seen),
        (Method::Get, "/app.js") => reply(200, "text/javascript; charset=utf-8", SCRIPT.into()),
        (Method::Get, "/stats.js") => {
            reply(200, "text/javascript; charset=utf-8", STATS_SCRIPT.into())
        }
        (Method::Get, "/app.css") => reply(200, "text/css; charset=utf-8", STYLE.into()),
        (Method::Get, "/fonts/STIXTwoMath-Regular.woff2") => {
            reply(200, "font/woff2", MATH_FONT.into())
        }
        (Method::Get, "/api/session") => match authenticate(app, req, &seen) {
            Ok(user) => json_reply(
                200,
                &json!({"user": user, "mode": format!("{:?}", app.serve.auth).to_lowercase(),
                        "csrf": app.csrf, "max_upload_mib": app.serve.max_upload_mib,
                        "logout_url": app.logout, "notice": app.notice}),
            ),
            Err((s, m)) => error(s, m),
        },
        (Method::Get, "/api/recent") => match authenticate(app, req, &seen) {
            Ok(_) => json_reply(200, &ingest::recent(&app.ctx, app.serve.recent)),
            Err((s, m)) => error(s, m),
        },
        (Method::Get, "/api/writers") => match authenticate(app, req, &seen) {
            Ok(_) => json_reply(200, &crate::writers::table(&app.ctx)),
            Err((s, m)) => error(s, m),
        },
        (Method::Post, "/api/upload") => match authenticate(app, req, &seen) {
            Ok(user) => match same_origin(app, req, &seen) {
                Ok(()) => upload(app, req, &user),
                Err(m) => error(403, m),
            },
            Err((s, m)) => error(s, m),
        },
        (Method::Post, "/api/consent" | "/api/capture/sender") => {
            match authenticate(app, req, &seen) {
                Ok(user) => match same_origin(app, req, &seen) {
                    Ok(()) if path == "/api/capture/sender" => capture_sender(app, req, &user),
                    Ok(()) => consent_entry(app, req, &user),
                    Err(m) => error(403, m),
                },
                Err((s, m)) => error(s, m),
            }
        }
        (Method::Get, "/api/captures" | "/api/capture" | "/api/ink" | "/api/analysis") => {
            reap(app);
            match authenticate(app, req, &seen) {
                Ok(_) => match path {
                    "/api/captures" => captures(app, &url),
                    "/api/capture" => capture_page(app, &url),
                    "/api/ink" => ink(app, &url),
                    _ => analysis_status(app, &url),
                },
                Err((s, m)) => error(s, m),
            }
        }
        (Method::Get, "/api/style/writers" | "/api/style/profile") => {
            match authenticate(app, req, &seen) {
                Ok(_) => match path {
                    "/api/style/writers" => style_writers(app),
                    _ => style_profile(app, &url),
                },
                Err((s, m)) => error(s, m),
            }
        }
        (Method::Post, "/api/style/compute" | "/api/style/generate") => {
            match authenticate(app, req, &seen) {
                Ok(_) => match same_origin(app, req, &seen) {
                    Ok(()) if path == "/api/style/generate" => style_generate(app, req),
                    Ok(()) => style_compute(app, &url),
                    Err(m) => error(403, m),
                },
                Err((s, m)) => error(s, m),
            }
        }
        (Method::Post, "/api/style/population" | "/api/style/population/export") => {
            match authenticate(app, req, &seen) {
                Ok(_) => match same_origin(app, req, &seen) {
                    Ok(()) if path == "/api/style/population" => style_population(app, req),
                    Ok(()) => style_population_export(app, req),
                    Err(m) => error(403, m),
                },
                Err((s, m)) => error(s, m),
            }
        }
        (Method::Post, "/api/inkml" | "/api/inkml/check") => match authenticate(app, req, &seen) {
            Ok(user) => match same_origin(app, req, &seen) {
                Ok(()) => raw_inkml(app, req, &user, path == "/api/inkml"),
                Err(m) => error(403, m),
            },
            Err((s, m)) => error(s, m),
        },
        (Method::Post, "/api/analyse" | "/api/route") => {
            reap(app);
            match authenticate(app, req, &seen) {
                Ok(user) => match same_origin(app, req, &seen) {
                    Ok(()) if path == "/api/analyse" => start_analysis(app, &url),
                    Ok(()) => route(app, req, &user),
                    Err(m) => error(403, m),
                },
                Err((s, m)) => error(s, m),
            }
        }
        _ => error(404, "not found"),
    }
}

/// Listen on `addr`. Returns the server; call [`run`] to serve.
pub fn bind(addr: SocketAddr) -> Result<Arc<Server>, String> {
    Server::http(addr)
        .map(Arc::new)
        .map_err(|e| format!("cannot listen on {addr}: {e}"))
}

/// Serve requests one at a time until the server is unblocked.
pub fn run(server: &Server, app: &App) {
    for mut req in server.incoming_requests() {
        let response = handle(app, &mut req);
        let _ = req.respond(response);
    }
}
