//! The upload service, over real HTTP on loopback, with synthetic ZIPs.
mod common;

use common::*;
use inkcommons_inbox::config::{AuthMode, Serve};
use inkcommons_inbox::server::{self, App};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";
const HOST: &str = "inkcommons.intra.example.org";

struct Running {
    addr: SocketAddr,
    server: Arc<tiny_http::Server>,
    thread: Option<std::thread::JoinHandle<()>>,
    csrf: String,
    root: std::path::PathBuf,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.server.unblock();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn start(name: &str, serve: Serve) -> Running {
    let ctx = context(name);
    let root = ctx.private_root.clone();
    let app = App::new(serve, ctx, TOKEN.into()).unwrap();
    let csrf = app.csrf.clone();
    let server = server::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = server.server_addr().to_ip().unwrap();
    let s = server.clone();
    let thread = std::thread::spawn(move || server::run(&s, &app));
    Running {
        addr,
        server,
        thread: Some(thread),
        csrf,
        root,
    }
}

struct Reply {
    status: u16,
    headers: String,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

fn request(r: &Running, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    let mut stream = TcpStream::connect(r.addr).unwrap();
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        r.addr
    );
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if method == "POST" && !headers.iter().any(|(k, _)| *k == "Content-Length") {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    let _ = stream.write_all(body);
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (headers, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = headers
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Reply {
        status,
        headers: headers.to_string(),
        body: body.to_string(),
    }
}

fn proxied<'a>(extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut h = vec![
        ("Remote-User", "maintainer"),
        ("Remote-Groups", "admin,users"),
        ("X-Ingest-Token", TOKEN),
    ];
    h.extend_from_slice(extra);
    h
}

#[test]
fn proxy_mode_needs_the_proxy_user_and_the_token() {
    let r = start("srv-proxy", Serve::default());
    assert_eq!(request(&r, "GET", "/api/session", &[], b"").status, 401);
    let no_token = request(
        &r,
        "GET",
        "/api/session",
        &[("Remote-User", "maintainer")],
        b"",
    );
    assert_eq!(no_token.status, 401);
    assert!(no_token.body.contains("token required"));
    let bad = request(
        &r,
        "GET",
        "/api/session",
        &[("Remote-User", "maintainer"), ("X-Ingest-Token", "nope")],
        b"",
    );
    assert_eq!(bad.status, 401);
    let ok = request(&r, "GET", "/api/session", &proxied(&[]), b"");
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert_eq!(ok.json()["user"], "maintainer");
    assert_eq!(ok.json()["csrf"], r.csrf.as_str());
    assert!(ok.headers.contains("Content-Security-Policy"));
    assert!(!ok.headers.to_ascii_lowercase().contains("set-cookie"));
}

#[test]
fn the_logout_link_is_in_the_session_and_the_page() {
    let r = start("srv-no-logout", Serve::default());
    let ok = request(&r, "GET", "/api/session", &proxied(&[]), b"");
    assert_eq!(ok.json()["logout_url"], "");
    let page = request(&r, "GET", "/", &[], b"");
    assert!(
        page.body.contains(r#"<a id="logout" href="" "#),
        "{}",
        page.body
    );

    let url = "https://auth.intra.example.org/logout?rd=https://inkcommons.intra.example.org/&x=1";
    let r = start(
        "srv-logout",
        Serve {
            logout_url: url.into(),
            ..Serve::default()
        },
    );
    let ok = request(&r, "GET", "/api/session", &proxied(&[]), b"");
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert_eq!(ok.json()["logout_url"], url);
    // The link shows before sign-in too, HTML-escaped.
    let page = request(&r, "GET", "/", &[], b"");
    assert!(
        page.body
            .contains(&format!(r#"href="{}""#, url.replace('&', "&amp;"))),
        "{}",
        page.body
    );
    let denied = request(&r, "GET", "/api/session", &[], b"");
    assert!(!denied.body.contains("auth.intra.example.org"));
}

#[test]
fn an_invalid_logout_url_stops_the_server() {
    let serve = Serve {
        logout_url: "http://auth.intra.example.org/logout".into(),
        ..Serve::default()
    };
    let err = App::new(serve, context("srv-bad-logout"), TOKEN.into())
        .err()
        .unwrap();
    assert!(err.contains("logout_url"), "{err}");
}

#[test]
fn the_token_can_be_waived_in_proxy_mode() {
    let r = start(
        "srv-waive",
        Serve {
            require_token: false,
            ..Serve::default()
        },
    );
    let ok = request(
        &r,
        "GET",
        "/api/session",
        &[("Remote-User", "maintainer")],
        b"",
    );
    assert_eq!(ok.status, 200);
}

#[test]
fn identity_headers_from_untrusted_addresses_are_refused() {
    let serve = Serve {
        trusted_proxies: vec!["172.20.0.0/16".into()],
        ..Serve::default()
    };
    let r = start("srv-untrusted", serve);
    let spoof = request(&r, "GET", "/api/session", &proxied(&[]), b"");
    assert_eq!(spoof.status, 403);
    assert!(spoof.body.contains("untrusted"));
    let spoof = request(&r, "GET", "/", &[("Remote-Email", "a@example.org")], b"");
    assert_eq!(spoof.status, 403);
    // Without identity headers: the page loads, the API does not.
    let plain = request(&r, "GET", "/api/session", &[("X-Ingest-Token", TOKEN)], b"");
    assert_eq!(plain.status, 403);
    // Forwarded headers from an untrusted peer do not change the base URL.
    let page = request(
        &r,
        "GET",
        "/",
        &[
            ("X-Forwarded-Host", "evil.example"),
            ("X-Forwarded-Proto", "https"),
            ("X-Forwarded-Prefix", "/x"),
        ],
        b"",
    );
    assert_eq!(page.status, 200);
    assert!(page.body.contains(r#"<base href="/">"#), "{}", page.body);
}

#[test]
fn allow_lists_check_user_and_groups() {
    let serve = Serve {
        allowed_groups: vec!["admin".into()],
        ..Serve::default()
    };
    let r = start("srv-groups", serve);
    let in_group = request(&r, "GET", "/api/session", &proxied(&[]), b"");
    assert_eq!(in_group.status, 200);
    let out = request(
        &r,
        "GET",
        "/api/session",
        &[
            ("Remote-User", "guest"),
            ("Remote-Groups", "users"),
            ("X-Ingest-Token", TOKEN),
        ],
        b"",
    );
    assert_eq!(out.status, 403);
    let serve = Serve {
        allowed_users: vec!["maintainer".into()],
        ..Serve::default()
    };
    let r = start("srv-users", serve);
    assert_eq!(
        request(&r, "GET", "/api/session", &proxied(&[]), b"").status,
        200
    );
    let other = request(
        &r,
        "GET",
        "/api/session",
        &[("Remote-User", "guest"), ("X-Ingest-Token", TOKEN)],
        b"",
    );
    assert_eq!(other.status, 403);
}

#[test]
fn uploads_need_csrf_and_same_origin_and_are_ingested() {
    let r = start("srv-upload", Serve::default());
    let zip = words_zip(true, false, true, false);
    let origin = format!("http://{}", r.addr);
    let post = |extra: &[(&str, &str)]| {
        let mut h = proxied(&[("Content-Type", "application/zip")]);
        h.extend_from_slice(extra);
        request(
            &r,
            "POST",
            "/api/upload?name=inkcommons%2Dcapture.zip",
            &h,
            &zip,
        )
    };
    let no_csrf = post(&[("Origin", &origin)]);
    assert_eq!(no_csrf.status, 403);
    assert!(no_csrf.body.contains("CSRF"));
    let cross = post(&[
        ("Origin", "https://evil.example"),
        ("X-CSRF-Token", &r.csrf),
    ]);
    assert_eq!(cross.status, 403);
    assert!(cross.body.contains("Origin"));
    let no_origin = post(&[("X-CSRF-Token", &r.csrf)]);
    assert_eq!(no_origin.status, 403);
    let site = post(&[
        ("Origin", &origin),
        ("X-CSRF-Token", &r.csrf),
        ("Sec-Fetch-Site", "cross-site"),
    ]);
    assert_eq!(site.status, 403);
    let ok = post(&[("Origin", &origin), ("X-CSRF-Token", &r.csrf)]);
    assert_eq!(ok.status, 200, "{}", ok.body);
    let report = ok.json();
    assert_eq!(report["status"], "accepted");
    assert_eq!(report["file"], "inkcommons-capture.zip");
    assert_eq!(report["uploaded_by"], "maintainer");
    assert_eq!(report["destination"], "captures/2026-01-02-words-fr");
    // Proxy origin from trusted forwarded headers.
    let forwarded = [
        ("X-Forwarded-Proto", "https"),
        ("X-Forwarded-Host", HOST),
        ("Origin", "https://inkcommons.intra.example.org"),
        ("X-CSRF-Token", r.csrf.as_str()),
    ];
    let dup = post(&forwarded);
    assert_eq!(dup.status, 200);
    assert_eq!(dup.json()["status"], "rejected");
    let recent = request(&r, "GET", "/api/recent", &proxied(&[]), b"");
    assert_eq!(recent.status, 200);
    let entries = &recent.json()["entries"];
    assert_eq!(entries.as_array().unwrap().len(), 2);
    assert_eq!(entries[1]["uploaded_by"], "maintainer");
    // No temporary file is left behind.
    assert_eq!(
        std::fs::read_dir(r.root.join("ingest/tmp"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn oversized_and_unlabelled_uploads_are_refused() {
    let r = start(
        "srv-size",
        Serve {
            max_upload_mib: 1,
            ..Serve::default()
        },
    );
    let origin = format!("http://{}", r.addr);
    let h = proxied(&[
        ("Origin", &origin),
        ("X-CSRF-Token", &r.csrf),
        ("Content-Type", "application/zip"),
        ("Content-Length", "1048577"),
    ]);
    let big = request(&r, "POST", "/api/upload?name=a.zip", &h, b"");
    assert_eq!(big.status, 413);
    let h = proxied(&[
        ("Origin", &origin),
        ("X-CSRF-Token", &r.csrf),
        ("Content-Type", "text/plain"),
    ]);
    assert_eq!(request(&r, "POST", "/api/upload", &h, b"x").status, 415);
}

#[test]
fn token_mode_works_without_a_proxy() {
    let serve = Serve {
        auth: AuthMode::Token,
        trusted_proxies: vec![],
        ..Serve::default()
    };
    let r = start("srv-token", serve);
    assert_eq!(request(&r, "GET", "/api/session", &[], b"").status, 401);
    assert_eq!(
        request(&r, "GET", "/api/session", &[("X-Ingest-Token", "x")], b"").status,
        401
    );
    let ok = request(&r, "GET", "/api/session", &[("X-Ingest-Token", TOKEN)], b"");
    assert_eq!(ok.json()["user"], "token");
    assert_eq!(
        request(&r, "GET", "/", &[("Remote-User", "x")], b"").status,
        403
    );
}

#[test]
fn the_page_works_at_the_root_and_under_a_prefix() {
    let r = start("srv-root", Serve::default());
    let page = request(&r, "GET", "/", &[], b"");
    assert!(page.body.contains(r#"<base href="/">"#));
    assert!(page.body.contains("data-i18n"));
    let page = request(
        &r,
        "GET",
        "/",
        &[
            ("X-Forwarded-Proto", "https"),
            ("X-Forwarded-Host", HOST),
            ("X-Forwarded-Prefix", "/ingest"),
        ],
        b"",
    );
    assert!(
        page.body
            .contains(r#"<base href="https://inkcommons.intra.example.org/ingest/">"#),
        "{}",
        page.body
    );
    let bad = request(
        &r,
        "GET",
        "/",
        &[
            ("X-Forwarded-Prefix", "/../x"),
            ("X-Forwarded-Host", "a\"b"),
        ],
        b"",
    );
    assert!(bad.body.contains(r#"<base href="/">"#));
    assert_eq!(request(&r, "GET", "/app.js", &[], b"").status, 200);
    assert_eq!(request(&r, "GET", "/nope", &[], b"").status, 404);

    let r = start(
        "srv-prefix",
        Serve {
            base_path: "/ingest".into(),
            ..Serve::default()
        },
    );
    let redirect = request(&r, "GET", "/ingest", &[], b"");
    assert_eq!(redirect.status, 308);
    assert!(
        redirect.headers.contains("Location: /ingest/"),
        "{}",
        redirect.headers
    );
    let page = request(&r, "GET", "/ingest/", &[], b"");
    assert!(page.body.contains(r#"<base href="/ingest/">"#));
    assert_eq!(request(&r, "GET", "/ingest/app.css", &[], b"").status, 200);
    assert_eq!(
        request(&r, "GET", "/ingest/api/session", &proxied(&[]), b"").status,
        200
    );
}
