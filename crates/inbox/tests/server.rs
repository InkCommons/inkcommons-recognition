//! The upload service, over real HTTP on loopback, with synthetic ZIPs.
mod common;

use common::*;
use inkcommons_graphometry::style::STYLE_VERSION;
use inkcommons_inbox::config::{AuthMode, Serve};
use inkcommons_inbox::server::{self, App};
use serde_json::{json, Value};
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
    let body = if headers
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        dechunk(body)
    } else {
        body.to_string()
    };
    let status = headers
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Reply {
        status,
        headers: headers.to_string(),
        body,
    }
}

/// Decode a chunked HTTP body (large replies).
fn dechunk(mut rest: &str) -> String {
    let mut out = String::new();
    while let Some((size, tail)) = rest.split_once("\r\n") {
        let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
        if n == 0 || tail.len() < n {
            break;
        }
        out.push_str(&tail[..n]);
        rest = tail[n..].trim_start_matches("\r\n");
    }
    out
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
    assert_eq!(request(&r, "GET", "/stats.js", &[], b"").status, 200);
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

// ---------------------------------------------------------------------------
// Captures, ink, analysis and routing.

/// A server over a private root that already holds filed captures.
fn start_filed(
    name: &str,
    zips: &[Vec<u8>],
    tweak: impl FnOnce(&mut App),
) -> (Running, Vec<String>) {
    start_filed_ids(name, zips, |app, _| tweak(app))
}

/// As [`start_filed`], the tweak also seeing the filed capture ids.
fn start_filed_ids(
    name: &str,
    zips: &[Vec<u8>],
    tweak: impl FnOnce(&mut App, &[String]),
) -> (Running, Vec<String>) {
    let ctx = context(name);
    let mut ids = Vec::new();
    for zip in zips {
        let report = inkcommons_inbox::ingest::ingest_bytes(&ctx, zip, "capture.zip", "test");
        let dest = report["destination"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        ids.push(dest.trim_start_matches("captures/").to_string());
    }
    let root = ctx.private_root.clone();
    let mut app = App::new(Serve::default(), ctx, TOKEN.into()).unwrap();
    tweak(&mut app, &ids);
    let csrf = app.csrf.clone();
    let server = server::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = server.server_addr().to_ip().unwrap();
    let s = server.clone();
    let thread = std::thread::spawn(move || server::run(&s, &app));
    (
        Running {
            addr,
            server,
            thread: Some(thread),
            csrf,
            root,
        },
        ids,
    )
}

fn get(r: &Running, path: &str) -> Reply {
    request(r, "GET", path, &proxied(&[]), b"")
}

fn route_post(r: &Running, body: &serde_json::Value) -> Reply {
    let origin = format!("http://{}", r.addr);
    let bytes = body.to_string();
    request(
        r,
        "POST",
        "/api/route",
        &proxied(&[
            ("Content-Type", "application/json"),
            ("Origin", &origin),
            ("X-CSRF-Token", &r.csrf),
        ]),
        bytes.as_bytes(),
    )
}

#[test]
fn capture_endpoints_need_authentication() {
    let (r, ids) = start_filed("srv-cap-auth", &[words_zip(true, true, true, true)], |_| {});
    let id = &ids[0];
    for path in [
        "/api/captures".to_string(),
        format!("/api/capture?id={id}"),
        format!("/api/ink?id={id}&sample=word-0001"),
        format!("/api/analysis?id={id}"),
    ] {
        let anonymous = request(&r, "GET", &path, &[], b"");
        assert_eq!(anonymous.status, 401, "{path}");
        let no_token = request(&r, "GET", &path, &[("Remote-User", "maintainer")], b"");
        assert_eq!(no_token.status, 401, "{path}");
        assert!(!anonymous.body.contains("word-0001") && !anonymous.body.contains("été"));
    }
    // State-changing endpoints also need the CSRF token and this origin.
    let origin = format!("http://{}", r.addr);
    let no_csrf = request(
        &r,
        "POST",
        &format!("/api/analyse?id={id}"),
        &proxied(&[("Origin", &origin)]),
        b"",
    );
    assert_eq!(no_csrf.status, 403);
    let body = serde_json::json!({"id": id, "route": "exclude"}).to_string();
    let cross = request(
        &r,
        "POST",
        "/api/route",
        &proxied(&[
            ("Content-Type", "application/json"),
            ("Origin", "https://evil.example"),
            ("X-CSRF-Token", &r.csrf),
        ]),
        body.as_bytes(),
    );
    assert_eq!(cross.status, 403);
    assert!(!r.root.join("registry.toml").exists());
}

#[test]
fn captures_are_listed_and_shown_without_paths() {
    let (r, ids) = start_filed(
        "srv-cap-show",
        &[words_zip(true, true, true, true), math_v2_zip()],
        |_| {},
    );
    let list = get(&r, "/api/captures");
    assert_eq!(list.status, 200, "{}", list.body);
    let rows = list.json()["captures"].as_array().unwrap().clone();
    assert_eq!(rows.len(), 2);
    let root = r.root.to_string_lossy().into_owned();
    assert!(!list.body.contains(&root));

    let detail = get(&r, &format!("/api/capture?id={}", ids[0]));
    assert_eq!(detail.status, 200, "{}", detail.body);
    assert!(!detail.body.contains(&root) && !detail.body.contains("Test Writer"));
    let d = detail.json();
    assert_eq!(d["meta"]["kind"], "words");
    assert_eq!(d["meta"]["licence"], "CC-BY-4.0");
    assert_eq!(d["meta"]["uses"]["training"], true);
    assert_eq!(d["meta"]["input"]["method"], "stylus-screen");
    assert_eq!(d["meta"]["counts"]["samples"], 2);
    assert_eq!(d["samples"][0]["prompt"], "été");
    assert_eq!(d["samples"][1]["reference"], "chats");
    assert_eq!(d["samples"][1]["reading"]["text"], "chal");
    assert_eq!(d["analysis"]["status"]["state"], "none");

    let ink = get(&r, &format!("/api/ink?id={}&sample=word-0001", ids[0]));
    assert_eq!(ink.status, 200);
    assert!(ink.headers.contains("image/svg+xml"));
    assert!(ink.body.starts_with("<svg") && ink.body.matches("<polyline").count() == 2);
    assert!(ink.body.contains("currentColor") && !ink.body.contains('#'));

    // The same endpoint gives the points with their time and pressure, for the replay.
    let timed = get(
        &r,
        &format!("/api/ink?id={}&sample=word-0001&format=json", ids[0]),
    );
    assert_eq!(timed.status, 200);
    assert!(timed.headers.contains("application/json"));
    let j = timed.json();
    assert_eq!(j["timed"], true);
    assert_eq!(j["pressure"], true);
    assert_eq!(j["strokes"].as_array().unwrap().len(), 2);
    assert_eq!(j["strokes"][0][1], json!([2.0, 4.0, 3.5, 0.5]));
    assert_eq!(j["strokes"][1][0], json!([10.0, 1.0, 0.0, 0.25]));
    assert_eq!(j["viewBox"].as_array().unwrap().len(), 4);
    assert!(!timed.body.contains("captures/") && !timed.body.contains(".zip"));

    let math = get(&r, &format!("/api/ink?id={}&sample=formula-0001", ids[1]));
    assert_eq!(math.status, 200, "{}", math.body);
}

#[test]
fn path_traversal_and_unknown_names_are_refused() {
    let (r, ids) = start_filed(
        "srv-cap-trav",
        &[words_zip(true, true, true, false)],
        |_| {},
    );
    let id = &ids[0];
    // A file next to the private root that must never be reachable.
    std::fs::write(r.root.join("secret.txt"), "secret").unwrap();
    for bad in [
        "..",
        "../secret.txt",
        "%2e%2e",
        "%2e%2e%2fsecret.txt",
        "a/b",
        "..%2f..%2fetc%2fpasswd",
        "%2fetc%2fpasswd",
        ".hidden",
        "x~..",
        "x~..%2f..",
    ] {
        let reply = get(&r, &format!("/api/capture?id={bad}"));
        assert_eq!(reply.status, 400, "{bad}: {}", reply.body);
        assert!(!reply.body.contains("secret"));
    }
    assert_eq!(get(&r, "/api/capture?id=2020-01-01-nothing").status, 404);
    for bad in [
        "..%2fmanifest",
        "manifest",
        "word-0001.inkml",
        "refs",
        "word-0009",
        "word-1",
    ] {
        let reply = get(&r, &format!("/api/ink?id={id}&sample={bad}"));
        assert!(
            reply.status == 400 || reply.status == 404,
            "{bad}: {}",
            reply.status
        );
        assert!(!reply.body.contains("<svg"));
    }
    // A symbolic link under captures/ is not followed.
    std::os::unix::fs::symlink(
        r.root.join("captures").join(id),
        r.root.join("captures/linked"),
    )
    .unwrap();
    assert_eq!(get(&r, "/api/capture?id=linked").status, 404);
    // A capture whose ZIP changed is not shown.
    let dir = r.root.join("captures").join(id);
    let mut bytes = std::fs::read(dir.join("capture.zip")).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(dir.join("capture.zip"), bytes).unwrap();
    let changed = get(&r, &format!("/api/capture?id={id}"));
    // The page may still hold the checked copy in memory; a new server re-reads it.
    drop(r);
    let ctx = {
        let mut c = inkcommons_inbox::ingest::Context::new(changed_root(&dir));
        c.date = Some("2026-01-02".into());
        c
    };
    let err = inkcommons_inbox::store::open(&ctx, id).err().unwrap();
    assert!(err.contains("SHA-256"), "{err}");
    assert!(changed.status == 200 || changed.status == 422);
}

fn changed_root(capture_dir: &std::path::Path) -> std::path::PathBuf {
    capture_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn routing_respects_contributor_uses_and_splits() {
    // Evaluation only: no training.
    let (r, ids) = start_filed(
        "srv-route-uses",
        &[words_zip(true, false, true, true)],
        |_| {},
    );
    let id = &ids[0];
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(detail["allowed"]["train"], false);
    assert_eq!(detail["allowed"]["eval"], true);
    let train = route_post(&r, &serde_json::json!({"id": id, "route": "train"}));
    assert_eq!(train.status, 403, "{}", train.body);
    assert!(train.body.contains("did not allow training"));
    assert!(!r.root.join("registry.toml").exists());
    // The split must be explicit, known, and test needs the confirmation.
    let no_split = route_post(&r, &serde_json::json!({"id": id, "route": "eval"}));
    assert_eq!(no_split.status, 400);
    let unknown = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "train"}),
    );
    assert_eq!(unknown.status, 400);
    let test = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "test"}),
    );
    assert_eq!(test.status, 400);
    assert!(test.body.contains("read once"));
    let unknown_sample = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "exclude", "samples": ["word-0009"]}),
    );
    assert_eq!(unknown_sample.status, 400);
    let extra_field = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "exclude", "path": "/etc"}),
    );
    assert_eq!(extra_field.status, 400);
    assert!(!r.root.join("registry.toml").exists());

    let ok = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "eval-private", "samples": ["word-0002"]}),
    );
    assert_eq!(ok.status, 200, "{}", ok.body);
    let ok = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "exclude", "samples": ["word-0001"], "note": "stray stroke"}),
    );
    assert_eq!(ok.status, 200, "{}", ok.body);
    let path = r.root.join("registry.toml");
    assert_eq!(inkcommons_inbox::util::mode(&path).unwrap(), 0o600);
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(detail["samples"][0]["route"]["route"], "exclude");
    assert_eq!(detail["samples"][1]["route"]["split"], "eval-private");

    // Round trip: the file reads back with its history and authors.
    let reg = inkcommons_inbox::registry::load(&r.root).unwrap();
    assert_eq!(reg.decisions.len(), 2);
    assert_eq!(reg.decisions[0].by, "maintainer");
    assert_eq!(reg.decisions[1].note, "stray stroke");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[[decision]]") && text.contains("zip_sha256"));
    let effective = inkcommons_inbox::registry::effective(&reg);
    assert_eq!(effective.values().next().unwrap().len(), 2);

    // Training allowed by a volunteer: the dataset register still bars
    // inkcommons-volunteer-words-v1 from training.
    let (r, ids) = start_filed(
        "srv-route-volunteer",
        &[words_zip(true, true, true, false)],
        |_| {},
    );
    let id = &ids[0];
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(detail["allowed"]["train"], false);
    let reason = detail["allowed"]["train_reason"].as_str().unwrap();
    assert!(reason.contains("inkcommons-volunteer-words-v1"), "{reason}");
    let train = route_post(&r, &serde_json::json!({"id": id, "route": "train"}));
    assert_eq!(train.status, 403, "{}", train.body);
    assert!(train.body.contains("prohibited"), "{}", train.body);
    assert!(!r.root.join("registry.toml").exists());

    // The maintainer's own ink, training allowed: train, then the test split
    // blocks training until cleared.
    let (r, ids) = start_filed_ids(
        "srv-route-train",
        &[words_zip(true, true, true, false)],
        |app, ids| app.ctx.own_captures = ids.to_vec(),
    );
    let id = &ids[0];
    let ok = route_post(&r, &serde_json::json!({"id": id, "route": "train"}));
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert_eq!(
        ok.json()["decision"]["samples"].as_array().unwrap().len(),
        2
    );
    let test = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "test", "confirm_test": true,
                            "samples": ["word-0001"]}),
    );
    assert_eq!(test.status, 200, "{}", test.body);
    let back = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "train", "samples": ["word-0001"]}),
    );
    assert_eq!(back.status, 403, "{}", back.body);
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(detail["reads_test"], true);
}

#[test]
fn maths_prompt_lists_fix_the_split_and_forbid_training() {
    let (r, ids) = start_filed("srv-route-math", &[math_v2_zip()], |_| {});
    let id = &ids[0];
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(detail["allowed"]["splits"], serde_json::json!(["dev"]));
    let wrong = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "eval-private"}),
    );
    assert_eq!(wrong.status, 400, "{}", wrong.body);
    let train = route_post(&r, &serde_json::json!({"id": id, "route": "train"}));
    assert_eq!(train.status, 403, "{}", train.body);
    let ok = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "dev"}),
    );
    assert_eq!(ok.status, 200, "{}", ok.body);
    // The reserved lists stay barred from training even when the
    // contributor allowed it: test (math-v1) and dev (math-v2).
    for (name, zip, split) in [
        (
            "srv-route-math-test-consent",
            allow_training(&math_v1_zip()),
            "test",
        ),
        (
            "srv-route-math-dev-consent",
            allow_training(&math_v2_zip()),
            "dev",
        ),
    ] {
        let (r, ids) = start_filed(name, &[zip], |_| {});
        assert!(!ids[0].is_empty(), "{name}: not filed");
        let detail = get(&r, &format!("/api/capture?id={}", ids[0])).json();
        assert_eq!(detail["meta"]["uses"]["training"], true);
        assert_eq!(detail["allowed"]["splits"], serde_json::json!([split]));
        assert_eq!(
            detail["allowed"]["train_reason"],
            "reserved test or dev prompt list"
        );
        let train = route_post(&r, &serde_json::json!({"id": ids[0], "route": "train"}));
        assert_eq!(train.status, 403, "{}", train.body);
        assert!(train.body.contains("reserved"), "{}", train.body);
    }
}

#[test]
fn analysis_needs_models_and_refuses_a_second_job() {
    let zip = words_zip(true, true, true, false);
    let origin_of = |r: &Running| format!("http://{}", r.addr);
    let analyse = |r: &Running, id: &str| {
        let origin = origin_of(r);
        request(
            r,
            "POST",
            &format!("/api/analyse?id={id}"),
            &proxied(&[("Origin", &origin), ("X-CSRF-Token", &r.csrf)]),
            b"",
        )
    };
    // No command: analyses are off.
    let (r, ids) = start_filed("srv-analyse-off", std::slice::from_ref(&zip), |_| {});
    assert_eq!(analyse(&r, &ids[0]).status, 503);
    // A command but no model cache.
    let (r, ids) = start_filed("srv-analyse-nomodel", std::slice::from_ref(&zip), |app| {
        app.analyse_command = vec!["true".into()];
    });
    let reply = analyse(&r, &ids[0]);
    assert_eq!(reply.status, 409);
    assert!(reply.body.contains("model_cache"), "{}", reply.body);
    let status = get(&r, &format!("/api/analysis?id={}", ids[0])).json();
    assert_eq!(status["ready"], false);
    assert_eq!(status["status"]["state"], "none");
}

#[test]
fn a_running_analysis_blocks_a_second_one() {
    let (r, ids) = start_filed(
        "srv-analyse-twice",
        &[words_zip(true, true, true, false)],
        |_| {},
    );
    let ctx = {
        let mut c = inkcommons_inbox::ingest::Context::new(r.root.clone());
        c.date = Some("2026-01-02".into());
        c
    };
    let loaded = inkcommons_inbox::store::open(&ctx, &ids[0]).unwrap();
    let dir = loaded.analysis_dir.clone();
    // A job that lives a few seconds.
    let mut first =
        inkcommons_inbox::analysis::start(&dir, &ids[0], &["sleep".into(), "3".into()]).unwrap();
    let state = inkcommons_inbox::analysis::status(&dir);
    assert_eq!(state["state"], "queued");
    assert!(state.get("pid").is_none());
    let second = inkcommons_inbox::analysis::start(&dir, &ids[0], &["true".into()]);
    assert!(second.unwrap_err().contains("already running"));
    assert_eq!(inkcommons_inbox::util::mode(&dir).unwrap(), 0o700);
    assert_eq!(
        inkcommons_inbox::util::mode(&dir.join("status.json")).unwrap(),
        0o600
    );
    first.kill().unwrap();
    first.wait().unwrap();
    // The process is gone without writing a result: reported as failed.
    assert_eq!(inkcommons_inbox::analysis::status(&dir)["state"], "failed");
}

#[test]
fn hand_filed_folders_are_read_by_zip_or_extracted_files() {
    let ctx = {
        let mut c = context("store-legacy");
        c.own_captures = vec!["2026-01-01-mine".into()];
        c
    };
    let caps = ctx.captures();
    // Two ZIPs in one folder, one listed in SHA256SUMS.
    let two = caps.join("2026-01-01-two");
    std::fs::create_dir_all(&two).unwrap();
    let a = words_zip(true, false, true, true);
    let b = words_zip(true, true, true, false);
    std::fs::write(two.join("a.zip"), &a).unwrap();
    std::fs::write(two.join("b.zip"), &b).unwrap();
    use sha2::Digest;
    std::fs::write(
        two.join("SHA256SUMS"),
        format!("{}  a.zip\n", hex::encode(sha2::Sha256::digest(&a))),
    )
    .unwrap();
    // A v1 capture extracted by hand: the maintainer's own ink.
    let mine = caps.join("2026-01-01-mine");
    std::fs::create_dir_all(&mine).unwrap();
    let files =
        inkcommons_inbox::zip::read(&words_zip(false, false, false, false), &ctx.limits).unwrap();
    let mut manifest: serde_json::Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
    manifest["version"] = 1.into();
    for k in ["contributor", "publishable", "input"] {
        manifest.as_object_mut().unwrap().remove(k);
    }
    for (name, bytes) in &files {
        let bytes = if name == "manifest.json" {
            serde_json::to_vec(&manifest).unwrap()
        } else {
            bytes.clone()
        };
        std::fs::write(mine.join(name), bytes).unwrap();
    }
    std::fs::write(mine.join("notes.txt"), "ignored").unwrap();
    // Loose ink only: listed, not readable.
    let loose = caps.join("2026-01-01-loose");
    std::fs::create_dir_all(&loose).unwrap();
    std::fs::write(loose.join("x.inkml"), "<ink/>").unwrap();

    let rows = inkcommons_inbox::store::list(&ctx, "received", true);
    let ids: Vec<&str> = rows.iter().filter_map(|r| r["id"].as_str()).collect();
    assert_eq!(
        ids,
        [
            "2026-01-01-two~a",
            "2026-01-01-two~b",
            "2026-01-01-mine",
            "2026-01-01-loose"
        ]
    );
    assert_eq!(rows[3]["readable"], false);
    let la = inkcommons_inbox::store::open(&ctx, "2026-01-01-two~a").unwrap();
    assert!(la.verified && !la.capture.training);
    let lb = inkcommons_inbox::store::open(&ctx, "2026-01-01-two~b").unwrap();
    assert!(!lb.verified && lb.capture.training);
    assert_ne!(la.analysis_dir, lb.analysis_dir);
    assert!(inkcommons_inbox::store::open(&ctx, "2026-01-01-two").is_err());
    assert!(inkcommons_inbox::store::open(&ctx, "2026-01-01-two~c").is_err());
    let m = inkcommons_inbox::store::open(&ctx, "2026-01-01-mine").unwrap();
    assert!(m.own && m.capture.evaluation && m.capture.training && !m.capture.publishable);
    assert!(inkcommons_inbox::store::open(&ctx, "2026-01-01-loose").is_err());
}

#[test]
fn the_evaluate_maths_list_goes_to_eval_private_only() {
    let (r, ids) = start_filed("srv-route-math-eval", &[math_eval_zip()], |_| {});
    let id = &ids[0];
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(
        detail["allowed"]["splits"],
        serde_json::json!(["eval-private"])
    );
    let test = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "test", "confirm_test": true}),
    );
    assert_eq!(test.status, 400, "{}", test.body);
    let ok = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "eval-private"}),
    );
    assert_eq!(ok.status, 200, "{}", ok.body);
}

#[test]
fn no_maths_test_or_dev_list_goes_to_training_even_with_consent() {
    // inkcommons-volunteer-math trains only from eval-extra sessions
    // (data/datasets.toml, 2026-12-30): every session of lists 1 to 7,
    // dev or test, stays barred from training whatever the contributor ticked.
    for (version, prompts) in [
        (1, ["m01", "m02", "m03"]),
        (2, ["d01", "d02", "d03"]),
        (3, ["t01", "t02", "t03"]),
        (4, ["u01", "u02", "u21"]),
        (5, ["g01", "g02", "g04"]),
        (6, ["h01", "h02", "h03"]),
        (7, ["i001", "i002", "i003"]),
    ] {
        let zip = allow_training(&common::math_list_zip(version, prompts));
        let (r, ids) = start_filed(&format!("srv-math-v{version}-no-train"), &[zip], |_| {});
        assert!(!ids[0].is_empty(), "math-v{version}: not filed");
        let detail = get(&r, &format!("/api/capture?id={}", ids[0])).json();
        assert_eq!(detail["meta"]["uses"]["training"], true, "math-v{version}");
        assert_eq!(
            detail["allowed"]["train"], false,
            "math-v{version}: {detail}"
        );
        assert_eq!(
            detail["allowed"]["train_reason"], "reserved test or dev prompt list",
            "math-v{version}"
        );
        let train = route_post(&r, &serde_json::json!({"id": ids[0], "route": "train"}));
        assert_eq!(train.status, 403, "math-v{version}: {}", train.body);
        assert!(
            train.body.contains("reserved"),
            "math-v{version}: {}",
            train.body
        );
    }
}

#[test]
fn the_evaluate_maths_list_may_go_to_training_with_consent() {
    // Without the contributor's training consent: refused.
    let (r, ids) = start_filed("srv-route-math-eval-noconsent", &[math_eval_zip()], |_| {});
    let detail = get(&r, &format!("/api/capture?id={}", ids[0])).json();
    assert_eq!(detail["allowed"]["train"], false);
    assert_eq!(
        detail["allowed"]["train_reason"],
        "the contributor did not allow training"
    );
    let train = route_post(&r, &serde_json::json!({"id": ids[0], "route": "train"}));
    assert_eq!(train.status, 403, "{}", train.body);
    drop(r);

    // With it: the list is not a reserved test or dev list, so training is
    // allowed, also for samples already in eval-private.
    let (r, ids) = start_filed(
        "srv-route-math-eval-train",
        &[allow_training(&math_eval_zip())],
        |_| {},
    );
    let id = &ids[0];
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(detail["allowed"]["train"], true, "{detail}");
    assert_eq!(
        detail["allowed"]["splits"],
        serde_json::json!(["eval-private"])
    );
    let eval = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "eval", "split": "eval-private", "samples": ["formula-0001"]}),
    );
    assert_eq!(eval.status, 200, "{}", eval.body);
    let train = route_post(
        &r,
        &serde_json::json!({"id": id, "route": "train", "note": "fine-tune"}),
    );
    assert_eq!(train.status, 200, "{}", train.body);
    assert_eq!(
        train.json()["decision"]["samples"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let detail = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(detail["routes"]["train"], 3, "{detail}");
}

// ---------------------------------------------------------------------------
// Raw InkML uploads, with synthetic files only.

/// A synthetic InkML: `lines` rows of `per_line` short strokes, with time and
/// pressure, and an optional truth annotation.
fn raw_inkml(truth: Option<&str>, lines: usize, per_line: usize) -> String {
    let mut traces = Vec::new();
    let mut t = 0.0;
    for line in 0..lines {
        for i in 0..per_line {
            let (x, y) = (i as f64 * 20.0, line as f64 * 60.0);
            traces.push(format!(
                "  <trace>{x} {y} {t} 0.4, {} {} {} 0.6, {} {y} {} 0.3</trace>",
                x + 5.0,
                y + 12.0,
                t + 16.0,
                x + 10.0,
                t + 32.0
            ));
            t += 250.0;
        }
    }
    let truth = truth
        .map(|t| format!("  <annotation type=\"truth\">{t}</annotation>\n"))
        .unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ink xmlns=\"http://www.w3.org/2003/InkML\">\n  <context>\n    <traceFormat>\n      <channel name=\"X\" type=\"decimal\"/>\n      <channel name=\"Y\" type=\"decimal\"/>\n      <channel name=\"T\" type=\"decimal\" units=\"ms\"/>\n      <channel name=\"F\" type=\"decimal\"/>\n    </traceFormat>\n  </context>\n{truth}  <annotation type=\"language\">fr</annotation>\n{}\n</ink>\n",
        traces.join("\n")
    )
}

fn raw_post(r: &Running, path: &str, body: &Value) -> Reply {
    let origin = format!("http://{}", r.addr);
    request(
        r,
        "POST",
        path,
        &proxied(&[
            ("Content-Type", "application/json"),
            ("Origin", &origin),
            ("X-CSRF-Token", &r.csrf),
        ]),
        body.to_string().as_bytes(),
    )
}

fn own_form(text: &str, lines: &str) -> Value {
    json!({"text": text, "type": "text", "lines": lines, "language": "fr",
           "input": "stylus-screen", "own": true})
}

#[test]
fn raw_inkml_is_checked_strictly() {
    use inkcommons_inbox::raw;
    assert!(raw::check(raw_inkml(None, 1, 2).as_bytes()).is_ok());
    // Malformed XML.
    assert!(raw::check(b"<ink xmlns=\"http://www.w3.org/2003/InkML\"><trace>1 2</ink>").is_err());
    // External entity (XXE): refused before any parsing.
    let xxe = "<?xml version=\"1.0\"?>\n<!DOCTYPE ink [<!ENTITY x SYSTEM \"file:///etc/passwd\">]>\n\
               <ink xmlns=\"http://www.w3.org/2003/InkML\"><annotation type=\"truth\">&x;</annotation>\
               <trace>1 2, 3 4</trace></ink>";
    let e = raw::check(xxe.as_bytes()).err().unwrap();
    assert!(e.contains("DTD"), "{e}");
    // Processing instructions and other roots.
    assert!(raw::check(b"<?xml version=\"1.0\"?><?evil x?><ink xmlns=\"http://www.w3.org/2003/InkML\"><trace>1 2</trace></ink>").is_err());
    assert!(raw::check(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>").is_err());
    // Channels: X, Y, T, F only.
    let odd = raw_inkml(None, 1, 1).replace("name=\"F\"", "name=\"Z\"");
    assert!(raw::check(odd.as_bytes())
        .err()
        .unwrap()
        .contains("channels"));
    // Limits: size and traces.
    let mut big = raw_inkml(None, 1, 1);
    big.push_str(&" ".repeat(raw::MAX_BYTES));
    assert!(raw::check(big.as_bytes()).err().unwrap().contains("larger"));
    let many = raw_inkml(None, 1, raw::MAX_TRACES + 1);
    assert!(raw::check(many.as_bytes())
        .err()
        .unwrap()
        .contains("traces"));
    // No ink at all.
    assert!(raw::check(b"<ink xmlns=\"http://www.w3.org/2003/InkML\"></ink>").is_err());
    // The truth annotation is only a suggestion; line count follows it.
    let c = raw::check(raw_inkml(Some("abc\ndef"), 2, 2).as_bytes()).unwrap();
    assert_eq!(c.truth.as_deref(), Some("abc\ndef"));
    assert!(c.timed && c.pressure);
    assert_eq!(c.summary()["lines"], 2);
}

#[test]
fn raw_inkml_uploads_are_filed_untouched_and_shown() {
    use std::os::unix::fs::PermissionsExt;
    let (r, _) = start_filed("raw-upload", &[], |_| {});
    let inkml = raw_inkml(Some("lecture du modèle"), 2, 3);

    // Check: summary and the truth prefill.
    let check = raw_post(
        &r,
        "/api/inkml/check",
        &json!({"name": "demo.inkml", "inkml": inkml}),
    );
    assert_eq!(check.status, 200, "{}", check.body);
    let c = check.json();
    assert_eq!(c["truth"], "lecture du modèle");
    assert_eq!(c["traces"], 6);
    assert_eq!(c["timed"], true);
    assert_eq!(c["name"], "demo.inkml");
    // Varying pen pressure: the form defaults to a pen tablet without screen.
    assert_eq!(c["input"], "pen-tablet");

    // Without CSRF: refused.
    let no_csrf = request(
        &r,
        "POST",
        "/api/inkml",
        &proxied(&[("Content-Type", "application/json")]),
        b"{}",
    );
    assert_eq!(no_csrf.status, 403);

    // A single-line form with a multi-line text is refused.
    let bad = raw_post(
        &r,
        "/api/inkml",
        &json!({"name": "demo.inkml", "inkml": inkml, "form": own_form("abc\ndef", "single")}),
    );
    assert_eq!(bad.status, 400, "{}", bad.body);

    // File it: the corrected, multi-line text.
    let filed = raw_post(
        &r,
        "/api/inkml",
        &json!({"name": "../demo.inkml", "inkml": inkml, "form": own_form("abc def\nghi", "multi")}),
    );
    assert_eq!(filed.status, 200, "{}", filed.body);
    let report = filed.json();
    assert_eq!(report["status"], "accepted");
    let id = report["id"].as_str().unwrap().to_string();
    assert!(id.ends_with("-inkml"), "{id}");
    let dir = r.root.join("captures").join(&id);
    assert_eq!(
        std::fs::read(dir.join("demo.inkml")).unwrap(),
        inkml.as_bytes()
    );
    for f in ["demo.inkml", "manifest.json", "CONSENT.md", "SHA256SUMS"] {
        let mode = std::fs::metadata(dir.join(f)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{f}");
    }
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["source"], "raw-inkml");
    assert_eq!(manifest["version"], 2);
    assert_eq!(manifest["own"], true);
    assert_eq!(manifest["lines"], "multi");
    assert_eq!(manifest["samples"][0]["prompt"], "abc def\nghi");
    let consent = std::fs::read_to_string(dir.join("CONSENT.md")).unwrap();
    assert!(
        !consent.contains("abc def"),
        "the expected text stays in the manifest"
    );

    // The same file again: duplicate.
    let again = raw_post(
        &r,
        "/api/inkml",
        &json!({"name": "demo.inkml", "inkml": inkml, "form": own_form("x", "single")}),
    );
    assert_eq!(again.status, 422);
    assert!(again.body.contains("duplicate"));

    // Listed and shown like the others, with the own-ink rules.
    let list = get(&r, "/api/captures").json();
    let row = list["captures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id.as_str())
        .unwrap()
        .clone();
    assert_eq!(row["readable"], true);
    assert_eq!(row["own"], true);
    let page = get(&r, &format!("/api/capture?id={id}"));
    assert_eq!(page.status, 200, "{}", page.body);
    let d = page.json();
    assert_eq!(d["meta"]["source"], "raw-inkml");
    assert_eq!(d["meta"]["verified"], true);
    assert_eq!(d["meta"]["lines"], "multi");
    assert_eq!(d["meta"]["uses"]["training"], true);
    assert_eq!(d["samples"][0]["prompt"], "abc def\nghi");
    assert_eq!(d["samples"][0]["reference"], "abc def ghi");
    assert_eq!(d["samples"][0]["lines"], 2);
    assert!(!page.body.contains(r.root.to_str().unwrap()));
    let ink = get(
        &r,
        &format!("/api/ink?id={id}&sample=word-0001&format=json"),
    );
    assert_eq!(ink.status, 200);
    assert_eq!(ink.json()["strokes"].as_array().unwrap().len(), 6);
    // Routing works; the folder changed by hand is refused.
    let routed = route_post(&r, &json!({"id": id, "route": "train"}));
    assert_eq!(routed.status, 200, "{}", routed.body);
    std::fs::write(dir.join("demo.inkml"), raw_inkml(None, 1, 1)).unwrap();
    let ctx = inkcommons_inbox::ingest::Context::new(r.root.clone());
    let e = inkcommons_inbox::store::open(&ctx, &id).err().unwrap();
    assert!(e.contains("SHA-256"), "{e}");
}

#[test]
fn raw_inkml_consent_is_enforced() {
    let (r, _) = start_filed("raw-consent", &[], |_| {});
    let inkml = raw_inkml(None, 1, 2);
    let form = |extra: Value| {
        let mut f = json!({"text": "abc", "type": "text", "lines": "single", "language": "en",
                           "input": "mouse", "own": false});
        for (k, v) in extra.as_object().unwrap() {
            f[k] = v.clone();
        }
        json!({"name": "x.inkml", "inkml": inkml, "form": f})
    };
    // No use at all: nothing is filed.
    assert_eq!(raw_post(&r, "/api/inkml", &form(json!({}))).status, 400);
    // Training without evaluation: refused, as for ZIPs.
    assert_eq!(
        raw_post(&r, "/api/inkml", &form(json!({"training": true}))).status,
        400
    );
    // Evaluation only: filed, and training is then forbidden.
    let filed = raw_post(&r, "/api/inkml", &form(json!({"evaluation": true})));
    assert_eq!(filed.status, 200, "{}", filed.body);
    let id = filed.json()["id"].as_str().unwrap().to_string();
    let train = route_post(&r, &json!({"id": id, "route": "train"}));
    assert_eq!(train.status, 403, "{}", train.body);
    let eval = route_post(
        &r,
        &json!({"id": id, "route": "eval", "split": "eval-private"}),
    );
    assert_eq!(eval.status, 200, "{}", eval.body);
    // Oversized body: refused before parsing.
    let big = json!({"name": "x.inkml", "inkml": "x".repeat(inkcommons_inbox::raw::MAX_BYTES + 1)});
    assert_eq!(raw_post(&r, "/api/inkml/check", &big).status, 413);
}

#[test]
fn hand_filed_raw_inkml_folders_derive_their_manifest() {
    let consent = "Text written by the maintainer on the demo, 2026-01-01.\n\
                   Vérité terrain (relue) :\nabc def\nghi\n\
                   Lecture du site (modèle) : zzz\nUsage : private.\n";
    let folder = "2026-01-01-raw-inkml";
    let make = |root: &std::path::Path| {
        let dir = root.join("captures").join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("demo-2026-01-01.inkml"),
            raw_inkml(Some("zzz"), 2, 2),
        )
        .unwrap();
        std::fs::write(dir.join("CONSENT.md"), consent).unwrap();
    };
    // Listed in own_captures: own-ink rules.
    let (r, _) = start_filed("raw-derived-own", &[], |app| {
        make(&app.ctx.private_root);
        app.ctx.own_captures = vec![folder.into()];
    });
    let d = get(&r, &format!("/api/capture?id={folder}")).json();
    assert_eq!(d["meta"]["source"], "raw-inkml-derived");
    assert_eq!(d["meta"]["own"], true);
    assert_eq!(d["meta"]["uses"]["training"], true);
    assert_eq!(d["meta"]["lines"], "multi");
    assert_eq!(d["samples"][0]["prompt"], "abc def\nghi");
    assert_eq!(d["samples"][0]["confirmed"], true);
    // Nothing was written in the folder.
    assert!(!r
        .root
        .join("captures")
        .join(folder)
        .join("manifest.json")
        .exists());
    drop(r);
    // Not listed: viewable, but no use is allowed.
    let (r, _) = start_filed("raw-derived-other", &[], |app| make(&app.ctx.private_root));
    let d = get(&r, &format!("/api/capture?id={folder}")).json();
    assert_eq!(d["meta"]["uses"]["evaluation"], false);
    let eval = route_post(
        &r,
        &json!({"id": folder, "route": "eval", "split": "eval-private"}),
    );
    assert_eq!(eval.status, 403, "{}", eval.body);
}

#[test]
fn multiline_samples_carry_the_split_of_their_prompt() {
    // The capture's manifest has no split: each sample's comes from the
    // prompt list (p01 and p08 dev, so valid; p09 test).
    let (r, ids) = start_filed("srv-multiline-split", &[multiline_fr_zip()], |_| {});
    let d = get(&r, &format!("/api/capture?id={}", ids[0])).json();
    assert_eq!(d["meta"]["kind"], "multiline");
    assert_eq!(d["meta"]["split"], "test");
    let splits: Vec<(String, String)> = d["samples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["prompt"].as_str().unwrap().into(),
                s["split"].as_str().unwrap_or("null").into(),
            )
        })
        .collect();
    let expected = [("p01", "valid"), ("p09", "test"), ("p08", "valid")];
    assert_eq!(
        splits,
        expected.map(|(p, s)| (p.to_string(), s.to_string()))
    );
}

#[test]
fn multiline_results_carry_the_line_segmentation() {
    let (r, _) = start_filed("raw-multiline-results", &[], |_| {});
    let inkml = raw_inkml(None, 2, 3);
    let filed = raw_post(
        &r,
        "/api/inkml",
        &json!({"name": "two.inkml", "inkml": inkml, "form": own_form("abc\ndef", "multi")}),
    );
    assert_eq!(filed.status, 200, "{}", filed.body);
    let id = filed.json()["id"].as_str().unwrap().to_string();
    let ctx = inkcommons_inbox::ingest::Context::new(r.root.clone());
    let l = inkcommons_inbox::store::open(&ctx, &id).unwrap();
    assert!(inkcommons_inbox::analysis::is_multiline(&l));
    // The same segmentation the analysis runs: two lines of three strokes.
    let ink = l.ink("word-0001").unwrap();
    let lines = inkcommons_recognizer::lines::segment_lines(&ink);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].strokes, vec![0, 1, 2]);
    // Results with a segmentation reach the page next to the readings.
    let results = json!({
        "version": 1, "capture": id, "zip_sha256": l.sha256, "kind": "words",
        "models": [], "readings": [], "aggregates": {},
        "samples": {"word-0001": {"output_type": "text", "models": {},
            "segmentation": {"expected": 2, "lines": [{"strokes": [0, 1, 2], "box": lines[0].bbox, "slope": 0.0}]}}},
    });
    std::fs::create_dir_all(&l.analysis_dir).unwrap();
    std::fs::write(l.analysis_dir.join("results.json"), results.to_string()).unwrap();
    let d = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(d["samples"][0]["segmentation"]["expected"], 2);
    assert_eq!(
        d["samples"][0]["segmentation"]["lines"][0]["strokes"],
        json!([0, 1, 2])
    );
    // The viewer highlights a line by these stroke numbers: they index the
    // strokes of `api/ink`, and every stroke is in exactly one line.
    let shown = get(
        &r,
        &format!("/api/ink?id={id}&sample=word-0001&format=json"),
    )
    .json();
    let count = shown["strokes"].as_array().unwrap().len();
    let mut all: Vec<usize> = lines
        .iter()
        .flat_map(|l| l.strokes.iter().map(|&s| s as usize))
        .collect();
    all.sort_unstable();
    assert_eq!(all, (0..count).collect::<Vec<_>>());
}

// ---------------------------------------------------------------------------
// Maths readings as MathML, and the final test lists.

#[test]
fn maths_references_come_with_mathml_and_the_list_latex() {
    let (r, ids) = start_filed("srv-math-render", &[math_v2_zip()], |_| {});
    let d = get(&r, &format!("/api/capture?id={}", ids[0])).json();
    let s = &d["samples"][0];
    let math = &s["math"];
    // The canonical tokens, the LaTeX as written in the prompt list, MathML.
    assert_eq!(math["tokens"], s["reference"]);
    assert!(math["tokens"].as_str().unwrap().contains(" { "));
    assert!(!math["latex"].as_str().unwrap().contains(" { "), "{math}");
    let mathml = math["mathml"].as_str().unwrap();
    assert!(mathml.starts_with("<math xmlns=\"http://www.w3.org/1998/Math/MathML\""));
    // Only presentation elements the page rebuilds.
    let allowed = [
        "math",
        "mrow",
        "mi",
        "mn",
        "mo",
        "mfrac",
        "msqrt",
        "mroot",
        "msub",
        "msup",
        "msubsup",
        "munder",
        "mover",
        "munderover",
    ];
    for tag in mathml.split('<').skip(1) {
        let name = tag
            .trim_start_matches('/')
            .split([' ', '>'])
            .next()
            .unwrap();
        assert!(allowed.contains(&name), "{name}");
    }
    // Words captures have none.
    let (r, ids) = start_filed(
        "srv-math-render-words",
        &[words_zip(true, true, true, false)],
        |_| {},
    );
    let d = get(&r, &format!("/api/capture?id={}", ids[0])).json();
    assert!(d["samples"][0]["math"].is_null());
}

#[test]
fn the_maths_font_is_served_from_this_origin_with_its_checksum() {
    use sha2::{Digest, Sha256};
    let (r, _) = start_filed("srv-math-font", &[], |_| {});
    let font = request(
        &r,
        "GET",
        "/fonts/STIXTwoMath-Regular.woff2",
        &proxied(&[]),
        b"",
    );
    assert_eq!(font.status, 200);
    assert!(font.headers.contains("font/woff2"));
    let page = get(&r, "/");
    assert!(page.headers.contains("font-src 'self'"), "{}", page.headers);
    let sums = include_str!("../assets/fonts/SHA256SUMS");
    for (bytes, name) in [
        (server::MATH_FONT, "STIXTwoMath-Regular.woff2"),
        (
            include_bytes!("../assets/fonts/OFL.txt").as_slice(),
            "OFL.txt",
        ),
    ] {
        let sum = hex::encode(Sha256::digest(bytes));
        assert!(sums.contains(&format!("{sum}  {name}")), "{name}: {sum}");
    }
    let css = include_str!("../assets/app.css");
    assert!(css.contains("url(\"fonts/STIXTwoMath-Regular.woff2\")"));
    assert!(!css.contains("http://") && !css.contains("https://"));
}

#[test]
fn the_diagnostic_list_is_analysed_on_its_dev_samples_per_category() {
    // g01 dev, g04 and g05 test: a test capture, yet analysed from the page.
    let (r, ids) = start_filed(
        "srv-diagnostic",
        &[math_list_zip(5, ["g01", "g04", "g05"])],
        |app| app.analyse_command = vec!["true".into()],
    );
    let id = &ids[0];
    let ctx = inkcommons_inbox::ingest::Context::new(r.root.clone());
    let l = inkcommons_inbox::store::open(&ctx, id).unwrap();
    std::fs::create_dir_all(&l.analysis_dir).unwrap();
    // Results with a reading of a test sample, put there by hand: it does
    // not reach the page; the dev sample's does.
    std::fs::write(
        l.analysis_dir.join("results.json"),
        json!({"zip_sha256": l.sha256,
               "aggregates": {"m": {"samples": 1, "by_category": {"lookalikes": {"samples": 1, "exact": 1, "rate": 0.0}}}},
               "samples": {"formula-0001": {"models": {"m": {"top": "x"}}},
                           "formula-0002": {"models": {"m": {"top": "y"}}}}})
        .to_string(),
    )
    .unwrap();
    let d = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(d["analysis"]["diagnostic"], true);
    assert_eq!(d["analysis"]["enabled"], true);
    assert!(d["analysis"]["blocked"].is_null());
    assert_eq!(
        d["analysis"]["aggregates"]["m"]["by_category"]["lookalikes"]["exact"],
        1
    );
    assert_eq!(d["samples"][0]["analysis"]["m"]["top"], "x");
    assert!(d["samples"][1]["analysis"].is_null());
    assert!(d["samples"][2]["analysis"].is_null());
}

#[test]
fn final_test_lists_are_never_analysed_from_the_page() {
    // math-v1 (test), even with every switch on and the warning confirmed.
    let (r, ids) = start_filed("srv-test-list", &[math_v1_zip()], |app| {
        app.analyse_command = vec!["true".into()];
    });
    let id = &ids[0];
    let origin = format!("http://{}", r.addr);
    for confirm in ["", "&confirm_test=1"] {
        let reply = request(
            &r,
            "POST",
            &format!("/api/analyse?id={id}{confirm}"),
            &proxied(&[("Origin", &origin), ("X-CSRF-Token", &r.csrf)]),
            b"",
        );
        assert_eq!(reply.status, 403, "{}", reply.body);
        assert!(reply.body.contains("final test list"), "{}", reply.body);
    }
    let dir = r.root.join("captures").join(id);
    assert!(!dir.join("analysis").exists(), "no job was started");
    // Results put there by hand do not reach the page either.
    let ctx = inkcommons_inbox::ingest::Context::new(r.root.clone());
    let l = inkcommons_inbox::store::open(&ctx, id).unwrap();
    std::fs::create_dir_all(&l.analysis_dir).unwrap();
    std::fs::write(
        l.analysis_dir.join("results.json"),
        json!({"zip_sha256": l.sha256, "aggregates": {"m": {"samples": 3}},
               "samples": {"formula-0001": {"models": {"m": {"top": "x"}}}}})
        .to_string(),
    )
    .unwrap();
    let d = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(d["analysis"]["enabled"], false);
    assert!(d["analysis"]["blocked"]
        .as_str()
        .unwrap()
        .contains("read once"));
    assert!(d["analysis"]["aggregates"].is_null());
    let s = &d["samples"][0];
    assert!(s["analysis"].is_null() && s["reading"].is_null());
    // The ink and the references are shown.
    assert!(s["math"]["mathml"].as_str().is_some());
    assert_eq!(
        get(&r, &format!("/api/ink?id={id}&sample=formula-0001")).status,
        200
    );
    // A dev list (math-v2) is not blocked by this rule.
    let (r, ids) = start_filed("srv-dev-list", &[math_v2_zip()], |app| {
        app.analyse_command = vec!["true".into()];
    });
    let d = get(&r, &format!("/api/capture?id={}", ids[0])).json();
    assert!(d["analysis"]["blocked"].is_null());
    assert_eq!(d["analysis"]["enabled"], true);
    assert_eq!(d["analysis"]["read_once_dev"], false);
    // The M8.18d dev list (math-v7) is dev data, yet read once only, after
    // training: never analysed from the page either.
    let zip = common::math_list_zip(7, ["i001", "i002", "i003"]);
    let (r, ids) = start_filed("srv-dev-once", &[zip], |app| {
        app.analyse_command = vec!["true".into()];
    });
    let id = &ids[0];
    let origin = format!("http://{}", r.addr);
    let reply = request(
        &r,
        "POST",
        &format!("/api/analyse?id={id}&confirm_test=1"),
        &proxied(&[("Origin", &origin), ("X-CSRF-Token", &r.csrf)]),
        b"",
    );
    assert_eq!(reply.status, 403, "{}", reply.body);
    assert!(reply.body.contains("M8.18d dev list"), "{}", reply.body);
    let d = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(d["analysis"]["enabled"], false);
    assert_eq!(d["analysis"]["read_once_dev"], true);
    assert!(d["analysis"]["blocked"]
        .as_str()
        .unwrap()
        .contains("read once"));
    assert!(!r.root.join("captures").join(id).join("analysis").exists());
}

// ---------------------------------------------------------------------------
// Key dates.

fn ats(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                match (k.as_str(), x) {
                    ("at", Value::String(s)) => out.push(s.clone()),
                    _ => ats(x, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| ats(x, out)),
        _ => {}
    }
}

#[test]
fn capture_dates_are_stored_in_utc_and_sorted() {
    let (r, ids) = start_filed(
        "srv-dates",
        &[
            words_zip(true, true, true, true),
            math_v2_zip(),
            math_v1_zip(),
        ],
        |_| {},
    );
    let (words, v2, v1) = (&ids[0], &ids[1], &ids[2]);
    // Stored by inkinbox: the intake log and a routing decision, UTC with Z.
    let log = r.root.join("ingest").join("log.jsonl");
    let text = std::fs::read_to_string(&log).unwrap();
    assert_eq!(text.lines().count(), 3);
    for line in text.lines() {
        let e: Value = serde_json::from_str(line).unwrap();
        let at = e["at"].as_str().unwrap();
        assert!(at.len() == 20 && at.ends_with('Z'), "{at}");
    }
    assert_eq!(
        route_post(&r, &json!({"id": words, "route": "exclude"})).status,
        200
    );
    let registry = std::fs::read_to_string(r.root.join("registry.toml")).unwrap();
    let decided: Vec<&str> = registry
        .lines()
        .filter(|l| l.starts_with("at = "))
        .collect();
    assert_eq!(decided.len(), 1);
    assert!(decided[0].ends_with("Z\""), "{}", decided[0]);

    // Legacy values are read tolerantly and never rewritten: an offset is
    // converted, a value without offset is read as UTC and flagged.
    let legacy = text
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let mut e: Value = serde_json::from_str(line).unwrap();
            e["at"] = json!(
                [
                    "2026-12-18T10:00:00Z",
                    "2026-12-19T09:30:00+01:00",
                    "2026-12-17T12:00:00"
                ][i]
            );
            e.to_string() + "\n"
        })
        .collect::<String>();
    std::fs::write(&log, &legacy).unwrap();
    let ctx = inkcommons_inbox::ingest::Context::new(r.root.clone());
    let lv2 = inkcommons_inbox::store::open(&ctx, v2).unwrap();
    std::fs::create_dir_all(&lv2.analysis_dir).unwrap();
    std::fs::write(
        lv2.analysis_dir.join("results.json"),
        json!({"zip_sha256": lv2.sha256, "finished": "2026-12-19T20:00:00Z", "samples": {}})
            .to_string(),
    )
    .unwrap();
    // Results next to a final test list do not count as an analysis.
    let lv1 = inkcommons_inbox::store::open(&ctx, v1).unwrap();
    std::fs::create_dir_all(&lv1.analysis_dir).unwrap();
    std::fs::write(
        lv1.analysis_dir.join("results.json"),
        json!({"zip_sha256": lv1.sha256, "finished": "2026-12-19T21:00:00Z", "samples": {}})
            .to_string(),
    )
    .unwrap();

    let list = get(&r, "/api/captures").json();
    assert_eq!(
        (list["sort"].as_str(), list["order"].as_str()),
        (Some("received"), Some("desc"))
    );
    let rows = list["captures"].as_array().unwrap();
    let order: Vec<&str> = rows.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(
        order,
        [v2.as_str(), words.as_str(), v1.as_str()],
        "newest received first"
    );
    let by_id = |id: &str| rows.iter().find(|c| c["id"] == id).unwrap()["dates"].clone();
    let dw = by_id(words);
    assert_eq!(dw["received"], json!({"at": "2026-12-18T10:00:00Z"}));
    assert_eq!(dw["captured"]["last"]["at"], "2026-01-02T03:04:05.678Z");
    assert_eq!(dw["captured"]["basis"], "run");
    assert_eq!(dw["decision"]["route"], "exclude");
    assert_eq!(dw["analysed"], Value::Null);
    let d2 = by_id(v2);
    assert_eq!(d2["received"], json!({"at": "2026-12-19T08:30:00Z"}));
    // The samples record when they were written: first pen-down to last pen-up.
    assert_eq!(
        d2["captured"],
        json!({"first": {"at": "2026-12-19T09:00:00.000Z"},
               "last": {"at": "2026-12-19T09:01:03.344Z"}, "basis": "samples"})
    );
    // Older captures without them: unknown.
    assert_eq!(by_id(v1)["captured"], Value::Null);
    assert_eq!(d2["decision"], Value::Null);
    assert_eq!(d2["analysed"]["at"], "2026-12-19T20:00:00Z");
    let d1 = by_id(v1);
    assert_eq!(
        d1["received"],
        json!({"at": "2026-12-17T12:00:00Z", "assumed_utc": true})
    );
    assert_eq!(d1["analysed"], json!({"reserved": "test"}));
    let mut all = Vec::new();
    ats(&list, &mut all);
    assert_eq!(all.len(), 8);
    assert!(all.iter().all(|a| a.ends_with('Z')), "{all:?}");
    // The legacy file is left as it was.
    assert_eq!(std::fs::read_to_string(&log).unwrap(), legacy);

    // Any date column, either way; unknown dates last.
    let ids_of = |path: &str| -> Vec<String> {
        get(&r, path).json()["captures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        ids_of("/api/captures?sort=received&order=asc"),
        [v1.as_str(), words.as_str(), v2.as_str()]
    );
    assert_eq!(ids_of("/api/captures?sort=decision")[0], *words);
    assert_eq!(ids_of("/api/captures?sort=analysed&order=asc")[0], *v2);
    assert_eq!(
        ids_of("/api/captures?sort=captured"),
        [v2.as_str(), words.as_str(), v1.as_str()],
        "latest writing first, unknown last"
    );
    assert_eq!(
        get(&r, "/api/captures?sort=nonsense").json()["sort"],
        "received"
    );

    // The capture page carries the same dates.
    let page = get(&r, &format!("/api/capture?id={words}")).json();
    assert_eq!(page["dates"], dw);

    // The page shows local time and keeps the UTC value in <time datetime>.
    let js = get(&r, "/app.js").body;
    assert!(js.contains("el('time', dateFormat().format(d))") && js.contains("e.dateTime = v.at"));
    assert!(
        !js.contains("timeZone"),
        "dates are shown in the browser's time zone"
    );
}

#[test]
fn session_runs_show_their_session() {
    let (srv, _) = start_filed("srv-session", &[session_zip()], |_| {});
    let math = std::fs::read_dir(srv.root.join("captures"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .find(|n| n.contains("-math-"))
        .unwrap();
    let d = get(&srv, &format!("/api/capture?id={math}")).json();
    assert_eq!(d["meta"]["kind"], "math");
    assert_eq!(d["meta"]["session"]["id"], "5e55104cafe00001");
    assert_eq!(d["meta"]["session"]["index"], 2);
    assert_eq!(d["meta"]["session"]["runs"], 3);
}

#[test]
fn the_sender_goes_to_the_consent_register_only() {
    let r = start("srv-consent", Serve::default());
    let origin = format!("http://{}", r.addr);
    let zip = words_zip(true, true, true, false);
    let up = request(
        &r,
        "POST",
        "/api/upload?name=capture.zip",
        &proxied(&[
            ("Content-Type", "application/zip"),
            ("Origin", &origin),
            ("X-CSRF-Token", &r.csrf),
        ]),
        &zip,
    );
    assert_eq!(up.status, 200, "{}", up.body);
    let sha = up.json()["sha256"].as_str().unwrap().to_string();
    let post = |body: Value, csrf: &str| {
        request(
            &r,
            "POST",
            "/api/consent",
            &proxied(&[
                ("Content-Type", "application/json"),
                ("Origin", &origin),
                ("X-CSRF-Token", csrf),
            ]),
            body.to_string().as_bytes(),
        )
    };
    let body = json!({"sha256": sha, "from": "Writer@Example.org", "received": "2026-01-02",
                      "subject": "[InkCommons] Contribution – words – 2026-01-01"});
    assert_eq!(post(body.clone(), "wrong").status, 403);
    let bad = post(json!({"sha256": sha, "from": "not an address"}), &r.csrf);
    assert!(!bad.body.contains("not an address"));
    assert_eq!(bad.status, 400, "{}", bad.body);
    assert_eq!(
        post(json!({"sha256": sha, "extra": 1}), &r.csrf).status,
        400
    );
    let ok = post(body.clone(), &r.csrf);
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(!ok.body.contains("example.org") && !ok.body.contains("Contribution"));
    assert!(ok.json()["entry"].as_str().unwrap().starts_with("r-"));
    assert_eq!(post(body, &r.csrf).status, 422, "one entry per ZIP");
    let register = std::fs::read_to_string(r.root.join("consent/register.json")).unwrap();
    assert!(register.contains("\"writer@example.org\""), "{register}");
    assert_eq!(
        inkcommons_inbox::util::mode(&r.root.join("consent/register.json")).unwrap(),
        0o600
    );
    assert_eq!(
        inkcommons_inbox::util::mode(&r.root.join("consent")).unwrap(),
        0o700
    );
    let log = std::fs::read_to_string(r.root.join("ingest/log.jsonl")).unwrap();
    assert!(!log.contains("example.org") && !log.contains("Contribution"));
    let recent = request(&r, "GET", "/api/recent", &proxied(&[]), b"");
    assert!(!recent.body.contains("example.org"));
}

#[test]
fn the_capture_page_shows_a_corrected_input_method_with_the_original() {
    let (r, ids) = start_filed("srv-correct", &[words_zip(true, true, true, false)], |_| {});
    let ctx = inkcommons_inbox::ingest::Context::new(r.root.clone());
    let l = inkcommons_inbox::store::open(&ctx, &ids[0]).unwrap();
    inkcommons_inbox::registry::correct_input(&r.root, &l, "pen-tablet", "declared later", "t")
        .unwrap();
    let page = get(&r, &format!("/api/capture?id={}", ids[0]));
    assert_eq!(page.status, 200, "{}", page.body);
    let input = &page.json()["meta"]["input"];
    assert_eq!(input["method"], "pen-tablet");
    assert_eq!(input["recorded"], "stylus-screen");
    assert_eq!(input["corrected"]["note"], "declared later");
    let list = get(&r, "/api/captures");
    assert!(
        list.body.contains("\"input_recorded\":\"stylus-screen\""),
        "{}",
        list.body
    );
    let session = get(&r, "/api/session");
    assert_eq!(session.json()["notice"], "");
}

fn add_sender(r: &Running, id: &str, sha: &str, address: &str, csrf: &str) -> Reply {
    request(
        r,
        "POST",
        "/api/capture/sender",
        &proxied(&[
            ("Content-Type", "application/json"),
            ("Origin", &format!("http://{}", r.addr)),
            ("X-CSRF-Token", csrf),
        ]),
        json!({"id":id,"sha256":sha,"from":address})
            .to_string()
            .as_bytes(),
    )
}

#[test]
fn missing_sender_can_be_added_once_without_echoing_it_or_changing_the_capture() {
    let (r, ids) = start_filed("late-sender", &[words_zip(true, true, true, false)], |_| {});
    let id = &ids[0];
    let page = || get(&r, &format!("/api/capture?id={id}"));
    let first = page().json();
    let sha = first["meta"]["sha256"].as_str().unwrap();
    assert_eq!(first["sender"], json!({"recorded":false,"session":false}));
    let post = |addr: &str| add_sender(&r, id, sha, addr, &r.csrf);
    let addr = "Writer@Example.org";
    assert_eq!(add_sender(&r, id, sha, addr, "wrong").status, 403);
    assert_eq!(
        add_sender(&r, id, &"0".repeat(64), addr, &r.csrf).status,
        409
    );
    let invalid = post("invalid@");
    assert_eq!(invalid.status, 400);
    assert!(!invalid.body.contains("invalid@"));
    assert!(!r.root.join("consent/register.json").exists());
    let ok = post(addr);
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert_eq!(ok.json(), json!({"recorded":true}));
    let after = page();
    assert!(!after.body.to_lowercase().contains("example.org"));
    let mut expected = first.clone();
    expected["sender"]["recorded"] = json!(true);
    assert_eq!(after.json(), expected);
    assert_eq!(post("someone@example.org").status, 409);
    let register = inkcommons_inbox::consent::load(&r.root).unwrap();
    assert_eq!(register.entries.len(), 1);
    assert_eq!(
        register.entries[0].sender.as_deref(),
        Some("writer@example.org")
    );
    assert!(register.entries[0].notice.is_none());
    assert!(!std::fs::read_to_string(r.root.join("ingest/log.jsonl"))
        .unwrap()
        .to_lowercase()
        .contains("example.org"));
}

#[test]
fn missing_sender_keeps_existing_details_and_refuses_restricted_entries() {
    use inkcommons_inbox::{consent, ingest};
    let (r, ids) = start_filed(
        "partial-sender",
        &[words_zip(true, true, true, false)],
        |_| {},
    );
    let ctx = ingest::Context::new(r.root.clone());
    let id = &ids[0];
    let page = || get(&r, &format!("/api/capture?id={id}")).json();
    let sha = page()["meta"]["sha256"].as_str().unwrap().to_owned();
    let details =
        consent::Sender::new(None, Some("2026-01-03"), Some("Letter"), Some("1.0")).unwrap();
    let entry = consent::record(&ctx, &sha, &details, "earlier").unwrap();
    let mut reg = consent::load(&r.root).unwrap();
    reg.entries[0].restricted = true;
    consent::save(&r.root, &reg).unwrap();
    let post = || add_sender(&r, id, &sha, "writer@example.org", &r.csrf);
    assert!(page()["sender"].is_null());
    assert_eq!(post().status, 409);
    reg.entries[0].restricted = false;
    consent::save(&r.root, &reg).unwrap();
    assert_eq!(page()["sender"]["recorded"], false);
    assert_eq!(post().status, 200);
    let after = consent::load(&r.root).unwrap();
    assert_eq!(after.entries.len(), 1);
    let e = &after.entries[0];
    assert_eq!(e.id, entry);
    assert_eq!(e.sender.as_deref(), Some("writer@example.org"));
    assert_eq!(e.recorded_by, "earlier");
    assert_eq!(e.received.as_deref(), Some("2026-01-03"));
    assert_eq!(e.subject.as_deref(), Some("Letter"));
    assert_eq!(e.notice.as_deref(), Some("1.0"));
    assert_eq!(e.history.last().unwrap().event, "sender-added");
    assert!(!serde_json::to_string(&e.history)
        .unwrap()
        .contains("writer@example.org"));
}

#[test]
fn missing_sender_on_a_session_run_covers_the_original_upload() {
    let (r, ids) = start_filed("session-sender", &[session_zip()], |_| {});
    let id = &ids[0];
    let page = get(&r, &format!("/api/capture?id={id}")).json();
    assert_eq!(page["sender"], json!({"recorded":false,"session":true}));
    let sha = page["meta"]["sha256"].as_str().unwrap();
    assert_eq!(
        add_sender(&r, id, sha, "author@example.org", &r.csrf).status,
        200
    );
    let reg = inkcommons_inbox::consent::load(&r.root).unwrap();
    assert_eq!(reg.entries.len(), 1);
    let e = &reg.entries[0];
    assert_ne!(e.upload.as_ref().unwrap().sha256, sha);
    assert_eq!(e.captures.len(), 3);
    for c in &e.captures {
        if let Some(other) = c.place.strip_prefix("captures/") {
            let detail = get(&r, &format!("/api/capture?id={other}")).json();
            assert_eq!(detail["sender"], json!({"recorded":true,"session":true}));
        }
    }
}

#[test]
fn missing_sender_reopens_the_zip_after_the_page_is_cached() {
    let (r, ids) = start_filed(
        "changed-sender",
        &[words_zip(true, true, true, false)],
        |_| {},
    );
    let id = &ids[0];
    let page = get(&r, &format!("/api/capture?id={id}")).json();
    let sha = page["meta"]["sha256"].as_str().unwrap();
    let zip = std::fs::read_dir(r.root.join("captures").join(id))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|s| s == "zip"))
        .unwrap();
    std::fs::write(zip, b"changed").unwrap();
    assert_eq!(
        add_sender(&r, id, sha, "author@example.org", &r.csrf).status,
        409
    );
    assert!(!r.root.join("consent/register.json").exists());
}

fn style_post(r: &Running, writer: &str, csrf: bool) -> Reply {
    let origin = format!("http://{}", r.addr);
    let mut h = vec![("Origin", origin.as_str())];
    if csrf {
        h.push(("X-CSRF-Token", r.csrf.as_str()));
    }
    request(
        r,
        "POST",
        &format!("/api/style/compute?writer={writer}"),
        &proxied(&h),
        b"",
    )
}

#[test]
fn style_profiles_are_private_and_refused_without_a_covering_notice() {
    use inkcommons_inbox::registry::{self, Request, Route};
    use std::os::unix::fs::PermissionsExt;
    let zips = [
        words_zip_texts(["chaton", "lune"]),
        words_zip_texts(["soleil", "nuage"]),
    ];
    let (r, ids) = start_filed_ids("srv-style", &zips, |app, ids| {
        let root = app.ctx.private_root.clone();
        app.ctx.own_captures = vec![ids[0].clone()];
        app.own_names = vec!["Sam Quill".into()];
        let own = inkcommons_inbox::store::open(&app.ctx, &ids[0]).unwrap();
        let req = Request {
            route: Route::Train,
            split: None,
            samples: None,
            confirm_test: false,
            note: String::new(),
        };
        registry::decide(&root, &own, &req, "test").unwrap();
        // A contributor who allowed training under notice 1.0.
        let other = inkcommons_inbox::store::open(&app.ctx, &ids[1]).unwrap();
        let sender = inkcommons_inbox::consent::Sender::new(
            Some("writer@example.org"),
            Some("2026-01-02"),
            None,
            Some("1.0"),
        )
        .unwrap();
        inkcommons_inbox::consent::record(&app.ctx, &other.sha256, &sender, "test").unwrap();
    });
    let writers = get(&r, "/api/style/writers").json();
    let list = writers["writers"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{writers}");
    assert_eq!(list[0]["id"], "own");
    assert!(list[0]["refusal"].is_null());
    let contributor = list[1]["id"].as_str().unwrap().to_string();
    assert!(list[1]["refusal"]
        .as_str()
        .unwrap()
        .contains("notice before 1.2"));
    // No address or name in the list.
    assert!(!writers.to_string().contains("example.org"));

    assert_eq!(get(&r, "/api/style/profile?writer=own").status, 404);
    assert_eq!(style_post(&r, "own", false).status, 403);
    assert_eq!(style_post(&r, "..%2Fx", true).status, 400);
    let computed = style_post(&r, "own", true);
    assert_eq!(computed.status, 200, "{}", computed.body);
    let summary = &computed.json()["summary"];
    assert_eq!(summary["samples"], 2);
    // No model cache in the test: built without letters, and said so.
    assert!(summary["alignment_unavailable"].is_string());
    let stored = r.root.join("graphometry/own.json");
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&stored), 0o600);
    assert_eq!(mode(&r.root.join("graphometry")), 0o700);
    let p = get(&r, "/api/style/profile?writer=own");
    assert_eq!(p.status, 200);
    assert_eq!(p.json()["format"], "inkcommons-style-profile");
    assert!(!p.body.contains("chaton"));
    let listed = get(&r, "/api/style/writers").json();
    assert_eq!(listed["writers"][0]["profile"]["samples"], 2);

    // Test generation: in memory, no text restriction for the maintainer's own ink.
    let generate = |text: &str| {
        let origin = format!("http://{}", r.addr);
        let body = json!({"writer": "own", "text": text, "seed": 2}).to_string();
        request(
            &r,
            "POST",
            "/api/style/generate",
            &proxied(&[
                ("Content-Type", "application/json"),
                ("Origin", &origin),
                ("X-CSRF-Token", &r.csrf),
            ]),
            body.as_bytes(),
        )
    };
    for allowed in ["Jean Dupont", "merci Quill", "signature", "Salut Antoine"] {
        let reply = generate(allowed);
        assert_eq!(reply.status, 200, "{allowed}: {}", reply.body);
    }
    assert!(!listed["writers"][0]["protected"].as_bool().unwrap());
    let preview = generate("le chat dort");
    assert_eq!(preview.status, 200, "{}", preview.body);
    let p = preview.json();
    assert!(
        p.is_object(),
        "{}",
        &preview.body[..preview.body.len().min(300)]
    );
    assert!(!p["preview"]["ink"]["strokes"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(p["real"]["capture"], ids[0].as_str());
    // Nothing was written but the profile.
    let files: Vec<_> = std::fs::read_dir(r.root.join("graphometry"))
        .unwrap()
        .collect();
    assert_eq!(files.len(), 1);

    // The contributor is refused, with the reason.
    let refused = style_post(&r, &contributor, true);
    assert_eq!(refused.status, 403);
    assert!(refused.body.contains("notice"), "{}", refused.body);
    let refused = get(&r, &format!("/api/style/profile?writer={contributor}"));
    assert_eq!(refused.status, 403);
    drop(r);

    // Under notice 1.2 the writer passes the gate, but volunteer words are still
    // barred from training: nothing to profile.
    let (r, _) = start_filed_ids("srv-style-notice", &zips[1..], |app, ids| {
        let other = inkcommons_inbox::store::open(&app.ctx, &ids[0]).unwrap();
        let sender = inkcommons_inbox::consent::Sender::new(
            Some("writer@example.org"),
            Some("2026-01-02"),
            None,
            Some("1.2"),
        )
        .unwrap();
        inkcommons_inbox::consent::record(&app.ctx, &other.sha256, &sender, "test").unwrap();
    });
    let writers = get(&r, "/api/style/writers").json();
    let w = &writers["writers"][0];
    assert!(w["refusal"].is_null(), "{writers}");
    let none = style_post(&r, w["id"].as_str().unwrap(), true);
    assert_eq!(none.status, 422, "{}", none.body);
    assert!(none.body.contains("no training-routed sample"));
}

/// Test generation for a contributor: notice 1.2 promised that their names and
/// signatures are never generated, later notices make no such promise.
#[test]
fn only_writers_under_notice_1_2_keep_the_name_and_signature_refusal() {
    for (notice, protected) in [("1.2", true), ("1.3", false)] {
        let zips = [words_zip_texts(["soleil", "nuage"])];
        let (r, _) = start_filed_ids(&format!("srv-names-{notice}"), &zips, |app, ids| {
            let other = inkcommons_inbox::store::open(&app.ctx, &ids[0]).unwrap();
            let sender = inkcommons_inbox::consent::Sender::new(
                Some("camille.martin@example.org"),
                Some("2026-01-02"),
                None,
                Some(notice),
            )
            .unwrap();
            inkcommons_inbox::consent::record(&app.ctx, &other.sha256, &sender, "test").unwrap();
        });
        let writers = get(&r, "/api/style/writers").json();
        let w = &writers["writers"][0];
        assert_eq!(w["protected"], protected, "{writers}");
        let id = w["id"].as_str().unwrap().to_string();
        stored_style_profile(&r.root, &id, 0.2);
        let generate = |text: &str| {
            let origin = format!("http://{}", r.addr);
            let body = json!({"writer": id, "text": text, "seed": 2}).to_string();
            request(
                &r,
                "POST",
                "/api/style/generate",
                &proxied(&[
                    ("Content-Type", "application/json"),
                    ("Origin", &origin),
                    ("X-CSRF-Token", &r.csrf),
                ]),
                body.as_bytes(),
            )
        };
        // Other people's names are always allowed.
        for allowed in ["Salut Antoine", "Cher Paul, merci", "Jean Dupont"] {
            let reply = generate(allowed);
            assert_eq!(reply.status, 200, "{notice} {allowed}: {}", reply.body);
        }
        let late = format!("{} et merci MARTIN", "le chat dort ".repeat(30));
        for (text, rule) in [
            ("bonjour Camille", "own name"),
            ("Camille Martin", "own name"),
            (late.as_str(), "own name"),
            ("lu et approuvé", "signature"),
        ] {
            let reply = generate(text);
            if protected {
                assert_eq!(reply.status, 422, "{notice} {text}");
                assert!(reply.body.contains(rule), "{}", reply.body);
                let body = reply.body.to_lowercase();
                assert!(
                    !body.contains("camille") && !body.contains("martin"),
                    "{body}"
                );
            } else {
                assert_eq!(reply.status, 200, "{notice} {text}: {}", reply.body);
            }
        }
    }
}

/// A tiny synthetic individual profile, stored as the page stores one.
fn stored_style_profile(root: &std::path::Path, id: &str, slant: f64) {
    let p = json!({
        "format": "inkcommons-style-profile", "version": 1,
        "catalogue": "inkcommons-graphometry-measures/1", "created": "2026-12",
        "tool": { "name": "inkcommons-graphometry", "version": "0.0.0",
                  "parameters": { "style_definitions": STYLE_VERSION } },
        "scope": "individual",
        "input": { "files": 1, "samples": 2, "strokes": 4, "text_aligned": false,
                   "roles": { "training": 2 }, "length_units": ["x_height"],
                   "channels": { "time": true, "pressure": "absent", "tilt": false } },
        "frame": { "length": "x_height", "origin": "letter baseline-left", "y": "up", "deslanted": true },
        "measures": { "word.slant": { "level": "word", "kind": "continuous", "unit": "ratio", "n": 8,
            "n_of": "words", "status": "ok", "coverage": 1.0, "within": { "mean": slant, "sd": 0.05 } } },
        "letters": {}, "marks": {}, "joins": {}, "layout": {}, "kinematics": {}, "pressure": {},
        "tilt": {}, "math": {},
        "privacy": { "classification": "personal", "publishable": false },
    });
    let dir = root.join("graphometry");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{id}.json")), p.to_string()).unwrap();
}

fn population_post(r: &Running, path: &str, body: &Value, csrf: bool) -> Reply {
    let origin = format!("http://{}", r.addr);
    let mut h = vec![
        ("Content-Type", "application/json"),
        ("Origin", origin.as_str()),
    ];
    if csrf {
        h.push(("X-CSRF-Token", r.csrf.as_str()));
    }
    request(r, "POST", path, &proxied(&h), body.to_string().as_bytes())
}

#[test]
fn style_populations_pool_allowed_writers_in_memory_and_export_from_five() {
    let texts = [
        ["chaton", "lune"],
        ["soleil", "nuage"],
        ["pomme", "poire"],
        ["arbre", "fleur"],
        ["route", "porte"],
        ["livre", "table"],
    ];
    let zips: Vec<Vec<u8>> = texts.iter().map(|t| words_zip_texts(*t)).collect();
    let (r, _) = start_filed_ids("srv-population", &zips, |app, ids| {
        app.ctx.own_captures = vec![ids[0].clone()];
        // Four contributors under notice 1.2, one under notice 1.0.
        for (i, id) in ids.iter().enumerate().skip(1) {
            let l = inkcommons_inbox::store::open(&app.ctx, id).unwrap();
            let notice = if i == 5 { "1.0" } else { "1.2" };
            let address = format!("writer{i}@example.org");
            let sender = inkcommons_inbox::consent::Sender::new(
                Some(&address),
                Some("2026-01-02"),
                None,
                Some(notice),
            )
            .unwrap();
            inkcommons_inbox::consent::record(&app.ctx, &l.sha256, &sender, "test").unwrap();
        }
    });
    let writers = get(&r, "/api/style/writers").json();
    let list = writers["writers"].as_array().unwrap();
    let allowed: Vec<String> = list
        .iter()
        .filter(|w| w["refusal"].is_null())
        .map(|w| w["id"].as_str().unwrap().to_string())
        .collect();
    let refused: Vec<String> = list
        .iter()
        .filter(|w| !w["refusal"].is_null())
        .map(|w| w["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(allowed.len(), 5, "{writers}");
    assert_eq!(refused.len(), 1, "{writers}");
    for (i, id) in allowed.iter().chain(&refused).enumerate() {
        stored_style_profile(&r.root, id, 0.1 * i as f64);
    }
    let files = || {
        std::fs::read_dir(r.root.join("graphometry"))
            .unwrap()
            .count()
    };
    assert_eq!(files(), 6);

    // Two writers: a preview, not exportable.
    let two = json!({ "writers": [allowed[0], allowed[1]], "compare": allowed[1] });
    let path = "/api/style/population";
    assert_eq!(population_post(&r, path, &two, false).status, 403);
    let reply = population_post(&r, path, &two, true);
    assert_eq!(reply.status, 200, "{}", reply.body);
    let v = reply.json();
    assert_eq!(v["exportable"], false);
    assert_eq!(v["profile"]["scope"], "population");
    assert_eq!(v["contributors"]["measures/word.slant"], 2);
    let z = &v["comparison"]["values"]["measures/word.slant"];
    assert!(z["z"].as_f64().unwrap() > 0.0, "{v}");
    assert_eq!(v["comparison"]["in_set"], true);
    // No address or name in the reply.
    assert!(!reply.body.contains("example.org"));
    let export = "/api/style/population/export";
    let refused_export = population_post(&r, export, &two, true);
    assert_eq!(refused_export.status, 403);
    assert!(refused_export.body.contains("5 writers"));

    // The gate holds for every writer of the set.
    let with_refused = json!({ "writers": [allowed[0], refused[0]] });
    let reply = population_post(&r, path, &with_refused, true);
    assert_eq!(reply.status, 403);
    assert!(reply.body.contains("notice"), "{}", reply.body);
    let unknown = json!({ "writers": [allowed[0], "nobody"] });
    assert_eq!(population_post(&r, path, &unknown, true).status, 403);
    let same = json!({ "writers": [allowed[0], allowed[0]] });
    assert_eq!(population_post(&r, path, &same, true).status, 422);
    let compare_refused = json!({ "writers": [allowed[0], allowed[1]], "compare": refused[0] });
    assert_eq!(
        population_post(&r, path, &compare_refused, true).status,
        403
    );

    // Five writers: exportable, as a download; nothing written on the server.
    let five = json!({ "writers": allowed });
    let reply = population_post(&r, path, &five, true);
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.json()["exportable"], true);
    let file = population_post(&r, export, &five, true);
    assert_eq!(file.status, 200, "{}", file.body);
    assert!(file
        .headers
        .to_lowercase()
        .contains("content-disposition: attachment"));
    let p = file.json();
    assert_eq!(p["population"]["writers"], 5);
    assert_eq!(p["privacy"]["publishable"], true);
    assert_eq!(p["measures"]["word.slant"]["status"], "ok");
    assert_eq!(files(), 6);

    // A profile of older definitions: flagged, never pooled or compared.
    let stored = r
        .root
        .join("graphometry")
        .join(format!("{}.json", allowed[1]));
    let mut old: Value = serde_json::from_slice(&std::fs::read(&stored).unwrap()).unwrap();
    old["tool"]["parameters"]["style_definitions"] = json!(STYLE_VERSION - 1);
    std::fs::write(&stored, old.to_string()).unwrap();
    let writers = get(&r, "/api/style/writers").json();
    let row = writers["writers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == allowed[1].as_str())
        .unwrap()
        .clone();
    assert_eq!(row["profile"]["current"], false, "{row}");
    let reply = population_post(&r, path, &five, true);
    assert_eq!(reply.status, 422, "{}", reply.body);
    assert!(reply.body.contains("recompute"));
    let others = json!({ "writers": [allowed[0], allowed[2]], "compare": allowed[1] });
    assert_eq!(population_post(&r, path, &others, true).status, 422);
}
