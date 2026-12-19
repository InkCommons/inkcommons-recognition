//! Configuration, read from a TOML file outside the repository, by default
//! `~/.config/inkcommons/ingest.toml`. Private paths come only from here or
//! from the environment, never from the repository.
use crate::util::{self, Cidr};
use serde::Deserialize;
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// Default port of `inkinbox serve`.
pub const DEFAULT_PORT: u16 = 8737;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    /// Trust Authelia's forward-auth headers from trusted proxies (default).
    #[default]
    Proxy,
    /// Token only, for direct use without a proxy.
    Token,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Serve {
    /// Address to listen on. Loopback by default, behind the reverse proxy.
    pub bind: String,
    pub port: u16,
    pub auth: AuthMode,
    /// In proxy mode, require the token as well as the proxy's headers.
    pub require_token: bool,
    /// Proxy source addresses whose identity and forwarded headers are trusted.
    pub trusted_proxies: Vec<String>,
    /// If either list is not empty, the user must be listed or in a listed group.
    pub allowed_users: Vec<String>,
    pub allowed_groups: Vec<String>,
    /// Path prefix the service is mounted under when the proxy does not
    /// strip it, for example `/ingest`. Empty at the root of a hostname.
    pub base_path: String,
    /// Origin the browser uses, for example `https://ink.intra.example.org`,
    /// accepted for the CSRF origin check in addition to the forwarded one.
    pub public_origin: String,
    /// Largest upload, in MiB.
    pub max_upload_mib: u64,
    /// Number of recent ingests listed on the page.
    pub recent: usize,
    /// Sign-out page of the proxy, for example Authelia's
    /// `https://auth.intra.example.org/logout?rd=…`. Empty: no link.
    pub logout_url: String,
}

impl Default for Serve {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".into(),
            port: DEFAULT_PORT,
            auth: AuthMode::Proxy,
            require_token: true,
            trusted_proxies: vec!["127.0.0.1/32".into(), "::1/128".into()],
            allowed_users: Vec::new(),
            allowed_groups: Vec::new(),
            base_path: String::new(),
            public_origin: String::new(),
            max_upload_mib: 64,
            recent: 20,
            logout_url: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Upload token, generated on the first `serve` or `token --rotate`.
    pub token: Option<String>,
    /// Private root holding `captures/` and `ingest/`. `$INKCOMMONS_PRIVATE` wins.
    pub private_root: Option<PathBuf>,
    /// Recognition checkout whose ignored `data/raw/` receives maths ZIPs.
    pub recognition_checkout: Option<PathBuf>,
    /// Rebuild `data/generated/inkcommons-volunteer-math` after a maths ZIP,
    /// as `scripts/add-math-capture.sh` does. Default true.
    pub rebuild_math: Option<bool>,
    /// Capture ids or folders under `captures/` holding the maintainer's own
    /// ink: evaluation and training are allowed (privately, outside any
    /// repository) whatever the manifest says. Never published.
    #[serde(default)]
    pub own_captures: Vec<String>,
    pub serve: Serve,
    pub analysis: Analysis,
}

/// `[analysis]`: local reading of filed captures by the current models.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Analysis {
    /// Directory of the pinned model bundles (`inkinbox models fetch`).
    /// Absolute, outside any Git working tree. Unset: no analysis.
    pub model_cache: Option<PathBuf>,
    /// Worker threads of an analysis, 1 or 2 (more is refused).
    pub threads: usize,
    /// Line models for words captures, by Hub tag.
    pub line_models: Vec<String>,
    /// Maths model for maths captures, by Hub tag.
    pub math_model: String,
    /// LaTeX token prior of maths readings (M8.11c), by tag; "" for none.
    /// Maths captures are then read without and with it.
    pub math_prior: String,
    /// Weight of the prior in the n-best rescoring.
    pub math_prior_weight: f32,
}

impl Default for Analysis {
    fn default() -> Self {
        let d = crate::analysis::Settings::default();
        Self {
            model_cache: None,
            threads: d.threads,
            line_models: d.line_models,
            math_model: d.math_model,
            math_prior: d.math_prior.unwrap_or_default(),
            math_prior_weight: d.math_prior_weight,
        }
    }
}

impl Analysis {
    /// Checked settings.
    pub fn settings(&self) -> Result<crate::analysis::Settings, String> {
        if !(1..=2).contains(&self.threads) {
            return Err("[analysis] threads must be 1 or 2".into());
        }
        if let Some(cache) = &self.model_cache {
            if !cache.is_absolute() {
                return Err("[analysis] model_cache must be an absolute path".into());
            }
            if let Some(repo) = cache.ancestors().find(|a| a.join(".git").exists()) {
                return Err(format!(
                    "[analysis] model_cache is inside the Git working tree {}",
                    repo.display()
                ));
            }
        }
        if !(self.math_prior_weight.is_finite() && (0.0..=4.0).contains(&self.math_prior_weight)) {
            return Err("[analysis] math_prior_weight must be between 0 and 4".into());
        }
        let prior = Some(&self.math_prior).filter(|p| !p.is_empty());
        for tag in self
            .line_models
            .iter()
            .chain([&self.math_model])
            .chain(prior)
        {
            if crate::models::pinned(tag).is_none() {
                return Err(format!("[analysis] unknown model {tag:?}"));
            }
        }
        if self.line_models.is_empty() {
            return Err("[analysis] line_models is empty".into());
        }
        Ok(crate::analysis::Settings {
            model_cache: self.model_cache.clone(),
            threads: self.threads,
            line_models: self.line_models.clone(),
            math_model: self.math_model.clone(),
            math_prior: Some(self.math_prior.clone()).filter(|p| !p.is_empty()),
            math_prior_weight: self.math_prior_weight,
        })
    }
}

/// Where the configuration lives: `$INKCOMMONS_INGEST_CONFIG`, else
/// `$XDG_CONFIG_HOME/inkcommons/ingest.toml`, else `~/.config/…`.
pub fn default_path() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("INKCOMMONS_INGEST_CONFIG") {
        return Ok(p.into());
    }
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(x) if !x.is_empty() => PathBuf::from(x),
        _ => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join(".config"),
    };
    Ok(base.join("inkcommons").join("ingest.toml"))
}

impl Config {
    /// Read the file; a missing file is an empty configuration.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let config: Config =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if config.token.is_some() {
            let mode = util::mode(path).map_err(|e| e.to_string())?;
            if mode & 0o077 != 0 {
                return Err(format!(
                    "{} holds the token but has mode {mode:o}: run chmod 600 on it",
                    path.display()
                ));
            }
        }
        config.serve.trusted()?;
        config.serve.logout()?;
        config.analysis.settings()?;
        Ok(config)
    }

    /// The private root, from `$INKCOMMONS_PRIVATE` or the file. It must be
    /// absolute and outside any Git working tree.
    pub fn private_root(&self) -> Result<PathBuf, String> {
        let root = std::env::var_os("INKCOMMONS_PRIVATE")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| self.private_root.clone())
            .ok_or("set INKCOMMONS_PRIVATE or private_root in the configuration")?;
        if !root.is_absolute() {
            return Err("the private root must be an absolute path".into());
        }
        if let Some(repo) = root.ancestors().find(|a| a.join(".git").exists()) {
            return Err(format!(
                "the private root is inside the Git working tree {}",
                repo.display()
            ));
        }
        Ok(root)
    }
}

impl Serve {
    pub fn trusted(&self) -> Result<Vec<Cidr>, String> {
        self.trusted_proxies
            .iter()
            .map(|c| Cidr::parse(c))
            .collect()
    }

    /// The mount prefix: empty, or `/a/b` without a trailing slash.
    pub fn base(&self) -> Result<String, String> {
        let base = self.base_path.trim_end_matches('/');
        if base.is_empty() || crate::server::valid_prefix(base) {
            Ok(base.to_string())
        } else {
            Err(format!("invalid base_path {:?}", self.base_path))
        }
    }

    /// The sign-out link: empty, an absolute `https` URL, or an `http` URL
    /// on localhost only.
    pub fn logout(&self) -> Result<String, String> {
        let url = self.logout_url.trim();
        if url.is_empty() {
            return Ok(String::new());
        }
        let bad = |why: &str| format!("invalid logout_url {:?}: {why}", self.logout_url);
        if url.len() > 2048
            || !url
                .bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'<' | b'>' | b'\\' | b'`'))
        {
            return Err(bad("unexpected characters"));
        }
        let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = url.strip_prefix("http://") {
            (false, r)
        } else {
            return Err(bad("not an absolute https URL"));
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.is_empty() || authority.contains('@') {
            return Err(bad("no host, or credentials in the URL"));
        }
        if !secure {
            let host = match authority.strip_prefix('[') {
                Some(v6) => v6.split(']').next().unwrap_or_default(),
                None => authority.split(':').next().unwrap_or_default(),
            };
            if !matches!(host, "localhost" | "127.0.0.1" | "::1") {
                return Err(bad("http is allowed for localhost only"));
            }
        }
        Ok(url.to_string())
    }

    /// The listening address. 0.0.0.0 and :: need an explicit flag.
    pub fn address(&self, allow_any: bool) -> Result<std::net::SocketAddr, String> {
        let ip: IpAddr = self
            .bind
            .parse()
            .map_err(|_| format!("bind must be an IP address, not {:?}", self.bind))?;
        if ip.is_unspecified() && !allow_any {
            return Err(format!(
                "refusing to listen on {ip} (every interface): bind to 127.0.0.1 or one LAN \
                 address, or pass --allow-any-address"
            ));
        }
        Ok((ip, self.port).into())
    }
}

/// The token in the file, or a new one written to it with mode 600.
pub fn ensure_token(path: &Path, rotate: bool) -> Result<String, String> {
    let config = Config::load(path)?;
    if let (Some(token), false) = (&config.token, rotate) {
        if token.len() < 32 {
            return Err("the token in the configuration is shorter than 32 characters".into());
        }
        return Ok(token.clone());
    }
    let token = util::random_hex(32).map_err(|e| e.to_string())?;
    let old = fs::read_to_string(path).unwrap_or_default();
    // Top-level key: it must come before the first table.
    let rest: String = old
        .lines()
        .filter(|l| !l.trim_start().starts_with("token"))
        .map(|l| format!("{l}\n"))
        .collect();
    let text = format!(
        "# Upload token of inkinbox. Keep this file mode 600.\ntoken = \"{token}\"\n{rest}"
    );
    toml::from_str::<Config>(&text).map_err(|e| format!("could not add the token: {e}"))?;
    if let Some(dir) = path.parent() {
        util::private_dir(dir).map_err(|e| e.to_string())?;
    }
    util::replace(path, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_loopback_proxy_mode_with_token() {
        let s = Serve::default();
        assert_eq!(s.address(false).unwrap().to_string(), "127.0.0.1:8737");
        assert_eq!(s.auth, AuthMode::Proxy);
        assert!(s.require_token);
    }

    #[test]
    fn any_address_needs_the_flag() {
        for bind in ["0.0.0.0", "::"] {
            let s = Serve {
                bind: bind.into(),
                ..Serve::default()
            };
            assert!(s.address(false).unwrap_err().contains("refusing"));
            assert!(s.address(true).is_ok());
        }
        let gateway = Serve {
            bind: "172.20.0.1".into(),
            ..Serve::default()
        };
        assert!(gateway.address(false).is_ok());
        let name = Serve {
            bind: "localhost".into(),
            ..Serve::default()
        };
        assert!(name.address(false).is_err());
    }

    #[test]
    fn logout_url_is_https_or_local_http() {
        let with = |u: &str| {
            Serve {
                logout_url: u.into(),
                ..Serve::default()
            }
            .logout()
        };
        assert_eq!(Serve::default().logout().unwrap(), "");
        let authelia =
            "https://auth.intra.example.org/logout?rd=https://inkcommons.intra.example.org/";
        assert_eq!(with(authelia).unwrap(), authelia);
        assert_eq!(
            with(" https://auth.intra.example.org ").unwrap(),
            "https://auth.intra.example.org"
        );
        for ok in [
            "http://localhost:9091/logout",
            "http://127.0.0.1/logout",
            "http://[::1]:8080/",
        ] {
            assert!(with(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://auth.intra.example.org/logout",
            "http://localhost.example.org/",
            "/logout",
            "auth.intra.example.org/logout",
            "javascript:alert(1)",
            "https://",
            "https:///logout",
            "https://user@auth.intra.example.org/",
            "https://auth.intra.example.org/a b",
            "https://auth.intra.example.org/\"x",
            "ftp://auth.intra.example.org/",
        ] {
            assert!(with(bad).is_err(), "{bad}");
        }
        let c: Config =
            toml::from_str("[serve]\nlogout_url = \"https://auth.intra.example.org/logout\"\n")
                .unwrap();
        assert_eq!(
            c.serve.logout().unwrap(),
            "https://auth.intra.example.org/logout"
        );
    }

    #[test]
    fn unknown_keys_are_errors() {
        assert!(toml::from_str::<Config>("[serve]\nbind = \"127.0.0.1\"\nfoo = 1\n").is_err());
        let c: Config = toml::from_str(
            "private_root = \"/srv/x\"\n[serve]\nauth = \"token\"\ntrusted_proxies = [\"172.20.0.0/16\"]\nallowed_groups = [\"admin\"]\n",
        )
        .unwrap();
        assert_eq!(c.serve.auth, AuthMode::Token);
        assert_eq!(c.serve.trusted().unwrap().len(), 1);
    }
}
