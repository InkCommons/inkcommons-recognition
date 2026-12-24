// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Offline HTML report of a style profile: one self-contained file, no script,
//! no external resource. It shows what the profile holds (counts, summary
//! measures, mean letter shapes, joins), never ink or text.
use serde_json::Value;
use std::fmt::Write;

/// Report language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "en" => Some(Self::En),
            "fr" => Some(Self::Fr),
            _ => None,
        }
    }
}

fn t(lang: Lang, key: &str) -> &'static str {
    let (en, fr) = match key {
        "title" => ("Style profile", "Profil de style"),
        "private" => (
            "Personal data. Do not commit, publish or share this file.",
            "Donnée personnelle. Ne pas versionner, publier ni partager ce fichier.",
        ),
        "input" => ("Input", "Entrées"),
        "measures" => ("Summary measures", "Mesures de synthèse"),
        "letters" => ("Letter shapes", "Formes des lettres"),
        "joins" => ("Joins", "Liaisons"),
        "marks" => ("Marks", "Signes diacritiques"),
        "pauses" => ("Pauses", "Pauses"),
        "measure" => ("Measure", "Mesure"),
        "status" => ("Status", "Statut"),
        "value" => ("Median or mean", "Médiane ou moyenne"),
        "spread" => ("Spread", "Dispersion"),
        "ci" => (
            "95% interval of the mean",
            "Intervalle à 95 % de la moyenne",
        ),
        "files" => ("Captures or files", "Captures ou fichiers"),
        "samples" => ("Samples used", "Échantillons utilisés"),
        "strokes" => ("Strokes", "Traits"),
        "excluded" => ("Left out", "Écartés"),
        "channels" => ("Channels", "Canaux"),
        "aligned" => ("Text aligned to ink", "Texte aligné sur l’encre"),
        "yes" => ("yes", "oui"),
        "no" => ("no", "non"),
        "none_letters" => (
            "No per-character alignment: letter shapes, joins and marks are unavailable.",
            "Pas d’alignement par caractère : formes, liaisons et signes indisponibles.",
        ),
        "bigram" => ("Pair", "Paire"),
        "p_connect" => ("Joined without lift", "Liée sans lever"),
        "created" => ("Created", "Créé"),
        "tool" => ("Tool", "Outil"),
        _ => ("?", "?"),
    };
    match lang {
        Lang::En => en,
        Lang::Fr => fr,
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn num(v: &Value) -> String {
    v.as_f64().map_or("–".into(), |x| {
        if x.abs() >= 100.0 {
            format!("{x:.0}")
        } else {
            format!("{x:.3}")
        }
    })
}

fn counts(v: &Value) -> String {
    v.as_object()
        .filter(|m| !m.is_empty())
        .map(|m| {
            m.iter()
                .map(|(k, n)| format!("{} {}", esc(k), n))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_else(|| "–".into())
}

fn centre(s: &Value) -> String {
    let w = &s["within"];
    if w["median"].is_number() {
        num(&w["median"])
    } else if w["mean"].is_number() {
        num(&w["mean"])
    } else if let Some(f) = w["frequencies"].as_object() {
        f.iter()
            .map(|(k, v)| format!("{} {}", esc(k), num(v)))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        "–".into()
    }
}

fn spread(s: &Value) -> String {
    let w = &s["within"];
    if w["q05"].is_number() {
        format!("{} – {}", num(&w["q05"]), num(&w["q95"]))
    } else if w["sd"].is_number() {
        format!("sd {}", num(&w["sd"]))
    } else {
        "–".into()
    }
}

fn status(s: &Value) -> String {
    let st = s["status"].as_str().unwrap_or("?");
    match s["reason"].as_str() {
        Some(r) => format!("{} ({}, n={})", esc(st), esc(r), s["n"]),
        None => format!("{} (n={})", esc(st), s["n"]),
    }
}

/// SVG of the mean shapes of one allograph, strokes in order, y up.
fn glyph(allograph: &Value) -> Option<String> {
    let strokes: Vec<Vec<(f64, f64)>> = allograph["strokes"]
        .as_array()?
        .iter()
        .filter_map(|s| {
            let mean = s["shape"]["mean"].as_array()?;
            Some(
                mean.iter()
                    .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
                    .collect(),
            )
        })
        .collect();
    if strokes.is_empty() {
        return None;
    }
    let all = strokes.iter().flatten();
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, -0.6f64, 1.0f64);
    for p in all {
        x0 = x0.min(p.0);
        x1 = x1.max(p.0);
        y0 = y0.min(p.1);
        y1 = y1.max(p.1);
    }
    let pad = 0.15;
    let (w, h) = (x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad);
    let mut svg = format!(
        "<svg viewBox=\"{:.3} {:.3} {:.3} {:.3}\" width=\"{:.0}\" height=\"72\" role=\"img\">\
         <line x1=\"{:.3}\" x2=\"{:.3}\" y1=\"0\" y2=\"0\" class=\"base\"/>\
         <line x1=\"{:.3}\" x2=\"{:.3}\" y1=\"-1\" y2=\"-1\" class=\"xh\"/>",
        x0 - pad,
        -y1 - pad,
        w,
        h,
        72.0 * w / h,
        x0 - pad,
        x1 + pad,
        x0 - pad,
        x1 + pad
    );
    for s in &strokes {
        let d: Vec<String> = s
            .iter()
            .map(|p| format!("{:.3},{:.3}", p.0, -p.1))
            .collect();
        let _ = write!(svg, "<polyline points=\"{}\"/>", d.join(" "));
    }
    svg.push_str("</svg>");
    Some(svg)
}

/// Render the report.
pub fn render(profile: &Value, lang: Lang) -> String {
    let mut h = String::new();
    let _ = write!(
        h,
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\">\
         <meta name=\"robots\" content=\"noindex\"><title>{}</title><style>\
         body{{font:15px/1.45 system-ui,sans-serif;max-width:64rem;margin:1.5rem auto;padding:0 1rem;color:#1d232a}}\
         .warn{{background:#fff3cd;border:1px solid #e0c36a;padding:.5rem .75rem;border-radius:4px}}\
         table{{border-collapse:collapse;margin:.5rem 0 1.5rem}}td,th{{border-bottom:1px solid #ddd;padding:.25rem .6rem;text-align:left;vertical-align:top}}\
         .g{{display:flex;flex-wrap:wrap;gap:.75rem}}.g figure{{margin:0;border:1px solid #ddd;border-radius:4px;padding:.3rem .5rem;text-align:center}}\
         svg polyline{{fill:none;stroke:#1d4f91;stroke-width:.06;stroke-linecap:round;stroke-linejoin:round}}\
         svg .base{{stroke:#999;stroke-width:.02}}svg .xh{{stroke:#ccc;stroke-width:.02;stroke-dasharray:.08}}\
         figcaption{{font-size:13px;color:#555}}</style></head><body>",
        match lang {
            Lang::En => "en",
            Lang::Fr => "fr",
        },
        t(lang, "title")
    );
    let _ = write!(
        h,
        "<h1>{}</h1><p class=\"warn\">{}</p>",
        t(lang, "title"),
        t(lang, "private")
    );
    let input = &profile["input"];
    let ch = &input["channels"];
    let yn = |b: bool| t(lang, if b { "yes" } else { "no" });
    let _ = write!(
        h,
        "<h2>{}</h2><table>\
         <tr><th>{}</th><td>{}</td></tr><tr><th>{}</th><td>{}</td></tr>\
         <tr><th>{}</th><td>{}</td></tr><tr><th>{}</th><td>{}</td></tr>\
         <tr><th>{}</th><td>time {}, pressure {}, tilt {}</td></tr>\
         <tr><th>{}</th><td>{}</td></tr>\
         <tr><th>lang</th><td>{}</td></tr><tr><th>input</th><td>{}</td></tr>\
         <tr><th>{}</th><td>{} · {} {}</td></tr></table>",
        t(lang, "input"),
        t(lang, "files"),
        input["files"],
        t(lang, "samples"),
        input["samples"],
        t(lang, "strokes"),
        input["strokes"],
        t(lang, "excluded"),
        counts(&input["excluded"]),
        t(lang, "channels"),
        yn(ch["time"].as_bool() == Some(true)),
        esc(ch["pressure"].as_str().unwrap_or("?")),
        yn(ch["tilt"].as_bool() == Some(true)),
        t(lang, "aligned"),
        yn(input["text_aligned"].as_bool() == Some(true)),
        counts(&input["languages"]),
        counts(&input["input_methods"]),
        t(lang, "created"),
        esc(profile["created"].as_str().unwrap_or("")),
        t(lang, "tool"),
        esc(profile["tool"]["version"].as_str().unwrap_or("")),
    );
    let _ = write!(
        h,
        "<h2>{}</h2><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>",
        t(lang, "measures"),
        t(lang, "measure"),
        t(lang, "value"),
        t(lang, "spread"),
        t(lang, "ci"),
        t(lang, "status")
    );
    if let Some(m) = profile["measures"].as_object() {
        for (k, s) in m {
            let ci = s["estimate"]["mean_ci95"]
                .as_array()
                .map(|a| format!("{} – {}", num(&a[0]), num(&a[1])))
                .unwrap_or_else(|| "–".into());
            let _ = write!(
                h,
                "<tr><td>{} <small>{}</small></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(k),
                esc(s["unit"].as_str().unwrap_or("")),
                centre(s),
                spread(s),
                ci,
                status(s)
            );
        }
    }
    h.push_str("</table>");
    let letters = profile["letters"].as_object().filter(|m| !m.is_empty());
    let _ = write!(h, "<h2>{}</h2>", t(lang, "letters"));
    match letters {
        None => {
            let _ = write!(h, "<p>{}</p>", t(lang, "none_letters"));
        }
        Some(letters) => {
            h.push_str("<div class=\"g\">");
            for (c, entry) in letters {
                let Some(all) = entry["allographs"].as_object() else {
                    continue;
                };
                for (name, a) in all {
                    if let Some(svg) = glyph(a) {
                        let _ = write!(
                            h,
                            "<figure>{svg}<figcaption>{} · {} · n={} · {}</figcaption></figure>",
                            esc(c),
                            esc(name),
                            a["n"],
                            num(&a["frequency"])
                        );
                    }
                }
            }
            h.push_str("</div>");
        }
    }
    if let Some(joins) = profile["joins"].as_object().filter(|m| !m.is_empty()) {
        let mut rows: Vec<(&String, &Value)> =
            joins.iter().filter(|(_, j)| j["status"] == "ok").collect();
        rows.sort_by_key(|(_, j)| std::cmp::Reverse(j["n"].as_u64().unwrap_or(0)));
        let _ = write!(
            h,
            "<h2>{}</h2><table><tr><th>{}</th><th>n</th><th>{}</th></tr>",
            t(lang, "joins"),
            t(lang, "bigram"),
            t(lang, "p_connect")
        );
        for (k, j) in rows.into_iter().take(40) {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(k),
                j["n"],
                num(&j["p_connect"]["within"]["mean"])
            );
        }
        h.push_str("</table>");
    }
    if let Some(marks) = profile["marks"].as_object().filter(|m| !m.is_empty()) {
        let _ = write!(h, "<h2>{}</h2><table>", t(lang, "marks"));
        for (k, m) in marks {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{}</td><td>dx {} · dy {}</td><td>{}</td></tr>",
                esc(k),
                status(m),
                centre(&m["position"]["dx"]),
                centre(&m["position"]["dy"]),
                centre(&m["timing"])
            );
        }
        h.push_str("</table>");
    }
    if let Some(p) = profile["kinematics"]["pauses"].as_object() {
        let _ = write!(h, "<h2>{}</h2><table>", t(lang, "pauses"));
        for (k, s) in p
            .iter()
            .filter(|(_, s)| s.is_object() && s.get("status").is_some())
        {
            let _ = write!(
                h,
                "<tr><td>{} ms</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(k),
                centre(s),
                spread(s),
                status(s)
            );
        }
        h.push_str("</table>");
    }
    h.push_str("</body></html>\n");
    h
}
