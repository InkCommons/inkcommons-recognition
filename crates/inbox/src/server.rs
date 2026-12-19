//! `inkinbox serve`: the private upload page. One thread, no outbound
//! network, no telemetry. Behind a reverse proxy with Authelia forward-auth
//! by default; token-only mode for direct use. See docs/data/ingest.md.
use crate::config::{AuthMode, Serve};
use crate::ingest::{self, Context};
use crate::util::{self, Cidr};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use tiny_http::{Header, Method, Request, Response, Server};

const PAGE: &str = include_str!("../assets/index.html");
const SCRIPT: &str = include_str!("../assets/app.js");
const STYLE: &str = include_str!("../assets/app.css");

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
            serve,
            ctx,
            token,
            csrf: util::random_hex(32).map_err(|e| e.to_string())?,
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
             img-src 'self'; base-uri 'self'; form-action 'none'; frame-ancestors 'none'",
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
    let query = url.split_once('?').map(|(_, q)| q).unwrap_or_default();
    let raw = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("name="))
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

trait Mode600 {
    fn mode_600(&mut self) -> &mut Self;
}

impl Mode600 for fs::OpenOptions {
    fn mode_600(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.mode(0o600)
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
        (Method::Get, "/app.css") => reply(200, "text/css; charset=utf-8", STYLE.into()),
        (Method::Get, "/api/session") => match authenticate(app, req, &seen) {
            Ok(user) => json_reply(
                200,
                &json!({"user": user, "mode": format!("{:?}", app.serve.auth).to_lowercase(),
                        "csrf": app.csrf, "max_upload_mib": app.serve.max_upload_mib,
                        "logout_url": app.logout}),
            ),
            Err((s, m)) => error(s, m),
        },
        (Method::Get, "/api/recent") => match authenticate(app, req, &seen) {
            Ok(_) => json_reply(200, &ingest::recent(&app.ctx, app.serve.recent)),
            Err((s, m)) => error(s, m),
        },
        (Method::Post, "/api/upload") => match authenticate(app, req, &seen) {
            Ok(user) => match same_origin(app, req, &seen) {
                Ok(()) => upload(app, req, &user),
                Err(m) => error(403, m),
            },
            Err((s, m)) => error(s, m),
        },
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
