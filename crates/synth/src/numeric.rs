//! Seeded numeric and mixed prompts for M2.7: numbers, decimals, dates,
//! times, prices, phone-like groups, percentages, units, ordinals, codes and
//! inline expressions, alone or inside short French and English sentences.
//!
//! ```text
//! inksynth numeric-texts --out data [--seed 1729]
//! inksynth numeric-texts --extended --out data/generated/m27d
//! ```
//!
//! Writes two registers in the `data/texts.toml` format, each with list
//! files under `texts/`: `texts-numeric.toml` for training and
//! `texts-numeric-eval.toml` for the M2.7 evaluation set. No prompt occurs
//! in both, or in the shipped prose register, even with different spacing.
//! The extended run writes only a replacement training register. It appends
//! the symbols held back in M2.7 after the original draws have finished.
//! All prompts are generated here: MIT, commercial use OK.
use crate::{embedded_list, engine_commit, Result, TEXTS};
use fastrand::Rng;
use inkcommons_cursive::{layout_french_hand, FrenchHand, FrenchStyle};
use inkcommons_eval::metrics::normalize;
use inkcommons_eval::texts::{self, Files, List, Prompts, Source, Texts};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::PathBuf;

const USAGE: &str = "inksynth numeric-texts --out DATA_DIR [--seed N | --extended]";
const ORIGINAL_SEED: u64 = 1729;
const HELD_BACK: &str = "²³±÷≤≥⩽⩾µ";
const CHECKED: &str = "2026-12-18";

/// Words and lines per split (train, valid, test) and language.
const TRAINING: ([usize; 3], [usize; 3]) = ([4000, 500, 500], [2000, 250, 250]);
const EVALUATION: ([usize; 3], [usize; 3]) = ([150, 150, 150], [150, 150, 150]);
const MAX_LINE: usize = 42;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    Fr,
    En,
}

impl Lang {
    fn tag(self) -> &'static str {
        match self {
            Self::Fr => "fr",
            Self::En => "en",
        }
    }

    fn pick<'a>(self, fr: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Fr => fr,
            Self::En => en,
        }
    }

    fn decimal_mark(self) -> char {
        self.pick(",", ".").chars().next().unwrap()
    }
}

fn choice<'a>(rng: &mut Rng, items: &[&'a str]) -> &'a str {
    items[rng.usize(..items.len())]
}

/// Integers with mostly short lengths, as people write them.
fn integer(rng: &mut Rng) -> String {
    let len = [1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 4, 4, 5, 6, 7][rng.usize(..15)];
    let mut s = rng.u8(1..10).to_string();
    for _ in 1..len {
        s.push(char::from(b'0' + rng.u8(..10)));
    }
    s
}

fn digits(rng: &mut Rng, n: usize) -> String {
    (0..n).map(|_| char::from(b'0' + rng.u8(..10))).collect()
}

/// Thousands in groups of three: a space in French, a comma in English.
fn grouped(rng: &mut Rng, lang: Lang) -> String {
    let n = rng.u32(1000..10_000_000).to_string();
    let mut out = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i) % 3 == 0 {
            out.push(lang.pick(" ", ",").chars().next().unwrap());
        }
        out.push(c);
    }
    out
}

fn decimal(rng: &mut Rng, lang: Lang) -> String {
    let whole = [rng.u32(0..10), rng.u32(0..100), rng.u32(0..1000)][rng.usize(..3)];
    let places = rng.usize(1..3);
    format!("{whole}{}{}", lang.decimal_mark(), digits(rng, places))
}

fn price(rng: &mut Rng, lang: Lang) -> String {
    let whole = rng.u32(1..500);
    let cents = if rng.bool() {
        format!("{}{:02}", lang.decimal_mark(), rng.u32(0..100))
    } else {
        String::new()
    };
    match lang {
        Lang::Fr => format!("{whole}{cents} €"),
        Lang::En => format!("€{whole}{cents}"),
    }
}

fn date(rng: &mut Rng, lang: Lang) -> String {
    let (d, m, y) = (rng.u32(1..29), rng.u32(1..13), rng.u32(1950..2041));
    match (lang, rng.u8(..3)) {
        (_, 0) => format!("{y}-{m:02}-{d:02}"),
        (Lang::Fr, 1) => format!("{d:02}/{m:02}/{y}"),
        (Lang::Fr, _) => format!("{d}/{m}/{}", y % 100),
        (Lang::En, 1) => format!("{m:02}/{d:02}/{y}"),
        (Lang::En, _) => format!("{d:02}/{m:02}/{y}"),
    }
}

fn time(rng: &mut Rng, lang: Lang, compact: bool) -> String {
    let (h, m) = (
        rng.u32(0..24),
        [0, 5, 10, 15, 20, 30, 45, rng.u32(0..60)][rng.usize(..8)],
    );
    match (lang, compact) {
        (Lang::Fr, true) => format!("{h}h{m:02}"),
        (Lang::Fr, false) if m == 0 => format!("{h} h"),
        (Lang::Fr, false) => format!("{h} h {m:02}"),
        (Lang::En, _) => format!("{h}:{m:02}"),
    }
}

/// Phone-like groups from ranges reserved for fiction where they exist:
/// 01 99 00 in France (ARCEP) and 020 7946 0 in the UK (Ofcom).
fn phone(rng: &mut Rng, lang: Lang) -> String {
    match lang {
        Lang::Fr => format!("01 99 00 {} {}", digits(rng, 2), digits(rng, 2)),
        Lang::En => format!("020 7946 0{}", digits(rng, 3)),
    }
}

fn ordinal(rng: &mut Rng, lang: Lang, plural: bool) -> String {
    let n = [1, 1, 2, 3, rng.u32(4..32), rng.u32(1..101)][rng.usize(..6)];
    match lang {
        Lang::Fr => match n {
            1 if plural => choice(rng, &["1er", "1re", "1ers", "1res"]).into(),
            1 => choice(rng, &["1er", "1re"]).into(),
            2 if rng.bool() => choice(rng, &["2nd", "2nde"]).into(),
            _ if plural => format!("{n}{}", choice(rng, &["e", "e", "es"])),
            _ => format!("{n}e"),
        },
        Lang::En => {
            let suffix = match (n % 10, n % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{n}{suffix}")
        }
    }
}

fn unit(rng: &mut Rng, lang: Lang) -> String {
    let value = if rng.bool() {
        integer(rng)
    } else {
        decimal(rng, lang)
    };
    let unit = choice(
        rng,
        &[
            "cm", "mm", "m", "km", "kg", "g", "mg", "L", "mL", "cL", "°C", "km/h", "m/s", "min",
            "s", "%", "m²", "cm²", "m³", "µm", "kWh", "V", "W", "Hz",
        ],
    );
    let space = if unit == "%" && lang == Lang::En {
        ""
    } else {
        " "
    };
    format!("{value}{space}{unit}")
}

fn letter(rng: &mut Rng) -> char {
    *rng.choice(&['x', 'y', 'n', 'a', 'b', 't', 'k']).unwrap()
}

/// One-dimensional expressions. The minus is the hyphen of the current
/// alphabet. M2.7d promotes previously held-back expressions after the draw.
fn expression(rng: &mut Rng, spaced: bool) -> String {
    let (a, b) = (rng.u32(1..13), rng.u32(1..13));
    let x = letter(rng);
    let parts: Vec<String> = match rng.u8(..14) {
        0 => vec![
            format!("{x}"),
            "+".into(),
            b.to_string(),
            "=".into(),
            (a + b).to_string(),
        ],
        1 => vec![
            a.to_string(),
            "×".into(),
            b.to_string(),
            "=".into(),
            (a * b).to_string(),
        ],
        2 => vec![
            format!("{a}{x}"),
            "-".into(),
            b.to_string(),
            "=".into(),
            rng.u32(0..50).to_string(),
        ],
        3 => vec![
            "y".into(),
            "=".into(),
            format!("{a}x"),
            "+".into(),
            b.to_string(),
        ],
        4 if rng.bool() => vec![(a + b).to_string(), ">".into(), a.to_string()],
        4 => vec![a.to_string(), "<".into(), (a + b).to_string()],
        5 => vec![
            "a²".into(),
            "+".into(),
            "b²".into(),
            "=".into(),
            "c²".into(),
        ],
        6 => vec![
            choice(rng, &["v", "d", "F", "P"]).into(),
            "=".into(),
            choice(rng, &["d/t", "v×t", "m×a", "U×I"]).into(),
        ],
        7 => vec![format!("{a}^{b}")],
        8 => vec![format!("({x}+{a})×{b}")],
        9 => vec![
            (a * b).to_string(),
            "÷".into(),
            b.to_string(),
            "=".into(),
            a.to_string(),
        ],
        10 => vec![
            x.to_string(),
            choice(rng, &["⩽", "⩾", "≤", "≥"]).into(),
            a.to_string(),
        ],
        11 => vec![format!("{x}²"), "=".into(), (a * a).to_string()],
        12 => vec![a.to_string(), "*".into(), b.to_string()],
        _ => vec![
            format!("{a},{b}"),
            "±".into(),
            format!("0,{}", rng.u8(1..10)),
        ],
    };
    parts.join(if spaced { " " } else { "" })
}

fn code(rng: &mut Rng) -> String {
    let upper = |rng: &mut Rng| char::from(b'A' + rng.u8(..26));
    match rng.u8(..5) {
        0 => format!("{}{}", upper(rng), rng.u32(1..1000)),
        1 => format!("{}-{}", upper(rng), digits(rng, 3)),
        2 => {
            let n = rng.usize(2..5);
            format!("{}{}{}", upper(rng), upper(rng), digits(rng, n))
        }
        3 => format!("{}/{}", rng.u32(1..100), rng.u32(2000..2041)),
        _ => digits(rng, 5),
    }
}

fn signed(rng: &mut Rng, lang: Lang) -> String {
    let sign = choice(rng, &["-", "+"]);
    let value = if rng.bool() {
        integer(rng)
    } else {
        decimal(rng, lang)
    };
    format!("{sign}{value}")
}

/// A single token without whitespace.
fn word(rng: &mut Rng, lang: Lang) -> String {
    match rng.u8(..12) {
        0..=2 => integer(rng),
        3 => decimal(rng, lang),
        4 => date(rng, lang),
        5 => time(rng, lang, true),
        6 => ordinal(rng, lang, true),
        7 => expression(rng, false),
        8 => code(rng),
        9 => signed(rng, lang),
        10 => format!("{}%", rng.u32(0..101)),
        _ => match lang {
            Lang::Fr => format!("{}€", rng.u32(1..1000)),
            Lang::En => price(rng, lang),
        },
    }
}

/// A short line with at least one space: a number with its unit or a
/// sentence with numbers in it.
fn line(rng: &mut Rng, lang: Lang) -> String {
    let n = integer(rng);
    let small = rng.u32(2..60);
    match rng.u8(..16) {
        0 => match lang {
            Lang::Fr => grouped(rng, lang),
            Lang::En => format!(
                "{} {}",
                grouped(rng, lang),
                choice(rng, &["people", "km", "votes", "words"])
            ),
        },
        1 => phone(rng, lang),
        2 => format!("{} {}", price(rng, lang), lang.pick("TTC", "each")),
        3 => unit(rng, lang),
        4 => expression(rng, true),
        5 => {
            let pct = rng.u32(0..101);
            match lang {
                Lang::Fr => format!(
                    "{} {pct} %",
                    choice(rng, &["TVA", "Remise", "Hausse de", "Soit"])
                ),
                Lang::En => format!(
                    "{} {pct}%",
                    choice(rng, &["VAT", "Discount", "Up", "About"])
                ),
            }
        }
        6 => {
            let month = rng.u32(1..13) as usize - 1;
            let fr = [
                "janvier",
                "février",
                "mars",
                "avril",
                "mai",
                "juin",
                "juillet",
                "août",
                "septembre",
                "octobre",
                "novembre",
                "décembre",
            ];
            let en = [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ];
            let (d, y) = (rng.u32(1..29), rng.u32(1950..2041));
            match lang {
                Lang::Fr => format!("le {d} {} {y}", fr[month]),
                Lang::En => format!("{} {d}, {y}", en[month]),
            }
        }
        7 => match lang {
            Lang::Fr => format!(
                "{} à {}",
                choice(rng, &["Départ", "Arrivée", "Rendez-vous", "Cours"]),
                time(rng, lang, false)
            ),
            Lang::En => format!(
                "{} at {}",
                choice(rng, &["Leaves", "Arrives", "Meet", "Class"]),
                time(rng, lang, false)
            ),
        },
        8 => match lang {
            Lang::Fr => {
                let compact = rng.bool();
                format!("Le bus {small} part à {}.", time(rng, lang, compact))
            }
            Lang::En => format!("Bus {small} leaves at {}.", time(rng, lang, false)),
        },
        9 => {
            let fr = [
                "chats", "pommes", "livres", "élèves", "pages", "jours", "billes", "œufs",
            ];
            let en = [
                "cats", "apples", "books", "pupils", "pages", "days", "marbles", "eggs",
            ];
            let i = rng.usize(..fr.len());
            match lang {
                Lang::Fr => format!(
                    "{} {small} {}.",
                    choice(rng, &["J’ai", "Il y a", "Nous avons"]),
                    fr[i]
                ),
                Lang::En => format!(
                    "{} {small} {}.",
                    choice(rng, &["I have", "There are", "We need"]),
                    en[i]
                ),
            }
        }
        10 => match lang {
            Lang::Fr => format!(
                "Rendez-vous le {} à {}.",
                date(rng, lang),
                time(rng, lang, true)
            ),
            Lang::En => format!(
                "See you on {} at {}.",
                date(rng, lang),
                time(rng, lang, false)
            ),
        },
        11 => {
            let t = rng.i32(-15..41);
            match lang {
                Lang::Fr => format!("Il fait {t} °C."),
                Lang::En => format!("It is {t} °C."),
            }
        }
        12 => match lang {
            Lang::Fr => format!(
                "{} {n}",
                choice(
                    rng,
                    &["Page", "Chapitre", "Salle", "Exercice", "N°", "Tél."]
                )
            ),
            Lang::En => format!(
                "{} {n}",
                choice(rng, &["Page", "Chapter", "Room", "Exercise", "No.", "Tel."])
            ),
        },
        13 => match lang {
            Lang::Fr => format!(
                "le {} {}",
                ordinal(rng, lang, false),
                choice(rng, &["jour", "étage", "siècle", "rang"])
            ),
            Lang::En => format!(
                "the {} {}",
                ordinal(rng, lang, false),
                choice(rng, &["day", "floor", "century", "row"])
            ),
        },
        14 => match lang {
            Lang::Fr => format!("Prix : {}", price(rng, lang)),
            Lang::En => format!("Total: {}", price(rng, lang)),
        },
        _ => match lang {
            Lang::Fr => format!("Calcule {}", expression(rng, true)),
            Lang::En => format!("Solve {}", expression(rng, true)),
        },
    }
}

/// Scalars every hand of the pinned engine can write after a letter.
fn renderable(text: &str, cache: &mut BTreeMap<char, bool>) -> bool {
    text.chars().all(|c| {
        c == ' '
            || *cache.entry(c).or_insert_with(|| {
                FrenchHand::ALL.into_iter().all(|hand| {
                    layout_french_hand(
                        &format!("a{c}"),
                        42,
                        &hand.pen(),
                        &FrenchStyle::default(),
                        hand,
                    )
                    .is_ok_and(|p| !p.is_empty())
                })
            })
    })
}

struct Pools {
    words: [Vec<String>; 3],
    lines: [Vec<String>; 3],
}

/// One scalar per CTC class, even when the pen draws a variant (ADR 0026).
fn target(text: &str) -> String {
    text.replace('⩽', "≤").replace('⩾', "≥").replace('−', "-")
}

/// A word such as `7*10` and a line such as `7 * 10` are one prompt.
fn key(text: &str) -> String {
    target(&normalize(text))
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Vary the lower bar without adding CTC classes or changing character
/// offsets. Reuse the sample seed without consuming the caller's RNG.
pub fn pen_text<'a>(source: &str, text: &'a str, seed: u64) -> std::borrow::Cow<'a, str> {
    if source.starts_with("inkcommons-numeric-extended-")
        && seed % 2 == 1
        && text.contains(['≤', '≥'])
    {
        text.replace('≤', "⩽").replace('≥', "⩾").into()
    } else {
        text.into()
    }
}

fn draw(
    rng: &mut Rng,
    lang: Lang,
    sizes: ([usize; 3], [usize; 3]),
    taken: &mut HashSet<String>,
    pending: &mut BTreeSet<String>,
    cache: &mut BTreeMap<char, bool>,
) -> Result<Pools> {
    let mut fill = |counts: [usize; 3], unit: fn(&mut Rng, Lang) -> String, spaced: bool| {
        let mut pools: [Vec<String>; 3] = Default::default();
        for (pool, &n) in pools.iter_mut().zip(&counts) {
            let mut attempts = 0;
            while pool.len() < n {
                attempts += 1;
                if attempts > 1000 * n {
                    return Err(format!("{}: cannot draw {n} distinct prompts", lang.tag()));
                }
                let text = unit(rng, lang);
                if text.contains(' ') != spaced || text.chars().count() > MAX_LINE {
                    continue;
                }
                if !renderable(&text, cache) {
                    pending.insert(format!("{}\t{text}", lang.tag()));
                    continue;
                }
                if taken.insert(key(&text)) {
                    pool.push(text);
                }
            }
        }
        Ok(pools)
    };
    let words = fill(sizes.0, word, false)?;
    let lines = fill(sizes.1, line, true)?;
    Ok(Pools { words, lines })
}

fn register(
    out: &std::path::Path,
    name: &str,
    header: &str,
    pools: Vec<(Lang, Pools)>,
) -> Result<()> {
    let mut sources = Vec::new();
    for (lang, pools) in pools {
        let tag = lang.tag();
        let (words, words_text) =
            List::encode(format!("texts/{tag}-{name}-words.txt"), pools.words);
        let (lines, lines_text) =
            List::encode(format!("texts/{tag}-{name}-lines.txt"), pools.lines);
        fs::write(out.join(&words.path), words_text)?;
        fs::write(out.join(&lines.path), lines_text)?;
        sources.push(Source {
            id: format!("inkcommons-{name}-{tag}"),
            language: tag.into(),
            url: "https://github.com/InkCommons/inkcommons-recognition/blob/main/crates/synth/src/numeric.rs".into(),
            licence: "MIT".into(),
            licence_url: "https://github.com/InkCommons/inkcommons-recognition/blob/main/LICENSE".into(),
            checked: CHECKED.into(),
            training: true,
            redistribute_derived: true,
            files: Some(Files { words, lines }),
            train: Prompts::default(),
            valid: Prompts::default(),
            test: Prompts::default(),
        });
    }
    let texts = Texts {
        source: sources,
        book: Vec::new(),
        formulas: Vec::new(),
    };
    let body = toml::to_string(&texts)?;
    let path = out.join(format!("texts-{name}.toml"));
    fs::write(&path, format!("{header}\n{body}"))?;
    texts::check_in(&fs::read_to_string(&path)?, out).map_err(|e| e.join("\n"))?;
    Ok(())
}

/// Select a single spelling across both languages and both units. Ordering
/// by a seeded digest avoids favouring whichever language sorts first.
fn extend_training(
    pools: &mut [(Lang, Pools)],
    taken: &mut HashSet<String>,
    pending: BTreeSet<String>,
) -> Result<()> {
    let mut candidates: Vec<_> = pending.into_iter().collect();
    candidates.sort_by_cached_key(|row| crate::sha256(&format!("{ORIGINAL_SEED}\t{row}")));
    let mut cache = BTreeMap::new();
    for row in candidates {
        let (tag, text) = row.split_once('\t').ok_or("missing prompt language")?;
        if !renderable(text, &mut cache) {
            return Err(format!("unsupported extended prompt: {text:?}").into());
        }
        if taken.insert(key(text)) {
            let (_, pool) = pools
                .iter_mut()
                .find(|(lang, _)| lang.tag() == tag)
                .ok_or("unknown prompt language")?;
            let unit = if text.contains(' ') {
                &mut pool.lines
            } else {
                &mut pool.words
            };
            unit[0].push(target(text));
        }
    }
    Ok(())
}

pub fn main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut out, mut seed, mut extended) = (None, ORIGINAL_SEED, false);
    while let Some(flag) = args.next() {
        if flag == "--extended" {
            extended = true;
            continue;
        }
        let value = args.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value)),
            "--seed" => seed = value.parse()?,
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    if extended && seed != ORIGINAL_SEED {
        return Err("the extended register must use the original M2.7 seed (1729)".into());
    }
    fs::create_dir_all(out.join("texts"))?;

    // Keep the shipped prose prompts out of both registers.
    let prose = texts::check_with(TEXTS, embedded_list).map_err(|e| e.join("\n"))?;
    let mut taken: HashSet<String> = prose
        .source
        .iter()
        .flat_map(|s| {
            s.splits()
                .map(|(_, p)| p.words.iter().chain(&p.lines).cloned().collect::<Vec<_>>())
        })
        .flatten()
        .map(|t| key(&t))
        .collect();
    let mut pending = BTreeSet::new();
    // Letting the new engine accept these during the draw would change the
    // RNG stream and put previously held-out examples into training.
    let mut cache = HELD_BACK.chars().map(|c| (c, false)).collect();
    let engine = engine_commit()?;
    let header = |kind: &str| {
        format!(
            "# Built by inksynth numeric-texts --seed {seed} ({kind}). Do not edit; rerun.\n\
             # engine_commit = {engine}\n\
             # Prompts generated by crates/synth/src/numeric.rs, MIT, commercial use allowed.\n\
             # Prompts outside the original M2.7 alphabet are in texts/numeric-pending.txt."
        )
    };
    // Evaluation first, from its own stream, so training never takes its prompts.
    let mut pools = Vec::new();
    for (i, lang) in [Lang::Fr, Lang::En].into_iter().enumerate() {
        let mut rng = Rng::with_seed(seed ^ (0xe7a1 + i as u64));
        pools.push((
            lang,
            draw(
                &mut rng,
                lang,
                EVALUATION,
                &mut taken,
                &mut pending,
                &mut cache,
            )?,
        ));
    }
    if !extended {
        register(
            &out,
            "numeric-eval",
            &header("M2.7 evaluation, never train on it"),
            pools,
        )?;
    }
    let mut pools = Vec::new();
    for (i, lang) in [Lang::Fr, Lang::En].into_iter().enumerate() {
        let mut rng = Rng::with_seed(seed.wrapping_add(i as u64));
        pools.push((
            lang,
            draw(
                &mut rng,
                lang,
                TRAINING,
                &mut taken,
                &mut pending,
                &mut cache,
            )?,
        ));
    }
    if extended {
        extend_training(&mut pools, &mut taken, pending)?;
        let header = format!(
            "# Built by inksynth numeric-texts --extended (M2.7d, seed {seed}).\n\
             # engine_commit = {engine}\n\
             # MIT. Use instead of texts-numeric.toml. Evaluation lists stay frozen."
        );
        return register(&out, "numeric-extended", &header, pools);
    }
    register(&out, "numeric", &header("M2.7 training share"), pools)?;
    let mut list = String::from(
        "# Prompts held back until the engine writes every scalar. language<TAB>prompt\n",
    );
    for line in &pending {
        list.push_str(line);
        list.push('\n');
    }
    fs::write(out.join("texts/numeric-pending.txt"), list)?;
    let missing: String = cache
        .iter()
        .filter(|(_, ok)| !**ok)
        .map(|(c, _)| *c)
        .collect();
    println!(
        "numeric texts in {}: {} pending prompts, M2.7 excludes {missing:?}",
        out.display(),
        pending.len()
    );
    Ok(())
}

const LONG_USAGE: &str = "inksynth long-number-texts --out DATA_DIR [--seed N]";
/// Long-number words and lines per split (train, valid, test) and language.
const LONG: ([usize; 3], [usize; 3]) = ([1500, 200, 200], [3000, 300, 300]);

/// Digits with a non-zero lead, `n` long.
fn lead(rng: &mut Rng, n: usize) -> String {
    format!("{}{}", rng.u8(1..10), digits(rng, n - 1))
}

/// Groups of three from the right, joined by `sep`.
fn group3(n: &str, sep: char) -> String {
    let mut out = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

/// A long dense number written without spaces (M2.10): 5 to 12 digits,
/// sometimes signed or with decimals.
fn long_word(rng: &mut Rng, lang: Lang) -> String {
    let len = rng.usize(5..13);
    let n = lead(rng, len);
    match rng.usize(..6) {
        0 => format!("-{n}"),
        1 => format!("{n}{}{}", lang.decimal_mark(), {
            let k = rng.usize(1..4);
            digits(rng, k)
        }),
        _ => n,
    }
}

/// A long grouped number (M2.10): thousands by three (a plain space in
/// French, the model's alphabet has no narrow space; a comma in English),
/// sometimes signed or with decimals, or phone-like groups of two.
fn long_line(rng: &mut Rng, lang: Lang) -> String {
    let sep = lang.pick(" ", ",").chars().next().unwrap();
    let len = rng.usize(5..16);
    let n = group3(&lead(rng, len), sep);
    match rng.usize(..8) {
        0 => format!("-{n}"),
        1 | 2 => format!("{n}{}{}", lang.decimal_mark(), {
            let k = rng.usize(1..4);
            digits(rng, k)
        }),
        3 => {
            let groups: Vec<String> = (0..rng.usize(4..7)).map(|_| digits(rng, 2)).collect();
            format!("0{} {}", rng.u8(1..10), groups.join(" "))
        }
        _ => n,
    }
}

/// `inksynth long-number-texts`: the M2.10 register of long dense and
/// grouped numbers, `texts-long-numbers.toml` with list files under
/// `texts/`. No prompt is in the prose or numeric registers, or among the
/// held-out line prompts (`data/prompts/line-heldout-v1.toml`), even with
/// different spacing. MIT, commercial use OK.
pub fn long_main(mut args: impl Iterator<Item = String>) -> Result<()> {
    let (mut out, mut seed) = (None, 2610u64);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(LONG_USAGE)?;
        match flag.as_str() {
            "--out" => out = Some(PathBuf::from(value)),
            "--seed" => seed = value.parse()?,
            _ => return Err(LONG_USAGE.into()),
        }
    }
    let out = out.ok_or(LONG_USAGE)?;
    fs::create_dir_all(out.join("texts"))?;
    let prose = texts::check_with(TEXTS, embedded_list).map_err(|e| e.join("\n"))?;
    let mut taken: HashSet<String> = prose
        .source
        .iter()
        .flat_map(|s| {
            s.splits()
                .map(|(_, p)| p.words.iter().chain(&p.lines).cloned().collect::<Vec<_>>())
        })
        .flatten()
        .map(|t| key(&t))
        .collect();
    for name in ["numeric", "numeric-eval"] {
        let path = out.join(format!("texts-{name}.toml"));
        let register =
            texts::check_in(&fs::read_to_string(&path)?, &out).map_err(|e| e.join("\n"))?;
        for s in &register.source {
            for (_, p) in s.splits() {
                taken.extend(p.words.iter().chain(&p.lines).map(|t| key(t)));
            }
        }
    }
    let heldout = inkcommons_eval::line_prompts::repository();
    taken.extend(heldout.prompts.iter().map(|p| key(&p.text)));
    let mut pending = BTreeSet::new();
    let mut cache = BTreeMap::new();
    let engine = engine_commit()?;
    let mut pools = Vec::new();
    for (i, lang) in [Lang::Fr, Lang::En].into_iter().enumerate() {
        let mut rng = Rng::with_seed(seed.wrapping_add(0x1010 + i as u64));
        let mut fill = |counts: [usize; 3], unit: fn(&mut Rng, Lang) -> String, spaced: bool| {
            let mut pools: [Vec<String>; 3] = Default::default();
            for (pool, &n) in pools.iter_mut().zip(&counts) {
                let mut attempts = 0;
                while pool.len() < n {
                    attempts += 1;
                    if attempts > 1000 * n {
                        return Err(format!("{}: cannot draw {n} long numbers", lang.tag()));
                    }
                    let text = unit(&mut rng, lang);
                    if text.contains(' ') != spaced || text.chars().count() > MAX_LINE {
                        continue;
                    }
                    if !renderable(&text, &mut cache) {
                        pending.insert(text);
                        continue;
                    }
                    if taken.insert(key(&text)) {
                        pool.push(text);
                    }
                }
            }
            Ok(pools)
        };
        let words = fill(LONG.0, long_word, false)?;
        let lines = fill(LONG.1, long_line, true)?;
        pools.push((lang, Pools { words, lines }));
    }
    if !pending.is_empty() {
        return Err(format!("{} long numbers the engine cannot write", pending.len()).into());
    }
    let header = format!(
        "# Built by inksynth long-number-texts --seed {seed} (M2.10 training share). Do not edit; rerun.\n\
         # engine_commit = {engine}\n\
         # Prompts generated by crates/synth/src/numeric.rs, MIT, commercial use allowed.\n\
         # None is in the prose or numeric registers or in data/prompts/line-heldout-v1.toml."
    );
    register(&out, "long-numbers", &header, pools)?;
    println!("long-number texts in {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn long_numbers_are_long_seeded_and_held_out() {
        let long = shipped("long-numbers");
        let all = prompts(&long);
        assert_eq!(all.len(), 2 * (1900 + 3600));
        let heldout: HashSet<String> = inkcommons_eval::line_prompts::repository()
            .prompts
            .iter()
            .map(|p| key(&p.text))
            .collect();
        let mut seen = HashSet::new();
        for t in [
            prompts(&shipped("numeric")),
            prompts(&shipped("numeric-eval")),
            all.clone(),
        ]
        .concat()
        {
            assert!(seen.insert(key(&t)), "duplicate {t:?}");
        }
        for t in &all {
            assert!(!heldout.contains(&key(t)), "{t:?} is held out");
            assert!(t.chars().filter(char::is_ascii_digit).count() >= 5, "{t:?}");
        }
        let mut a = Rng::with_seed(9);
        let mut b = Rng::with_seed(9);
        assert_eq!(long_line(&mut a, Lang::Fr), long_line(&mut b, Lang::Fr));
        assert_eq!(group3("1234567", ' '), "1 234 567");
    }

    fn shipped(name: &str) -> Texts {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let input = fs::read_to_string(data.join(format!("texts-{name}.toml"))).unwrap();
        texts::check_in(&input, &data).unwrap()
    }

    fn prompts(texts: &Texts) -> Vec<String> {
        texts
            .source
            .iter()
            .flat_map(|s| {
                s.splits()
                    .map(|(_, p)| p.words.iter().chain(&p.lines).cloned().collect::<Vec<_>>())
            })
            .flatten()
            .collect()
    }

    #[test]
    fn shipped_registers_are_disjoint_and_sized() {
        let training = shipped("numeric");
        let evaluation = shipped("numeric-eval");
        let prose = texts::check_with(TEXTS, embedded_list).unwrap();
        let mut seen = HashSet::new();
        for text in [prompts(&prose), prompts(&evaluation), prompts(&training)].concat() {
            assert!(seen.insert(key(&text)), "duplicate {text:?}");
        }
        for (texts, (words, lines)) in [(&training, TRAINING), (&evaluation, EVALUATION)] {
            for source in &texts.source {
                for ((_, pool), (w, l)) in source.splits().into_iter().zip(words.iter().zip(&lines))
                {
                    assert_eq!((pool.words.len(), pool.lines.len()), (*w, *l));
                    assert!(pool.lines.iter().all(|l| l.chars().count() <= MAX_LINE));
                }
            }
        }
        // Every pool has digits, and the training share covers each digit
        // and each renderable maths symbol the alphabet will gain.
        let all: String = prompts(&training).concat();
        for c in "0123456789*<=>^×°€%,.:/-+".chars() {
            assert!(all.contains(c), "missing {c}");
        }
        for c in "²³±÷≤≥⩽⩾µ".chars() {
            assert!(!all.contains(c), "unrenderable {c}");
        }
    }

    #[test]
    fn generators_are_seeded_and_respect_units() {
        let mut cache = BTreeMap::new();
        for lang in [Lang::Fr, Lang::En] {
            let draw_all = |seed| {
                let mut rng = Rng::with_seed(seed);
                (0..200)
                    .map(|_| (word(&mut rng, lang), line(&mut rng, lang)))
                    .collect::<Vec<_>>()
            };
            assert_eq!(draw_all(5), draw_all(5));
            for (w, l) in draw_all(5) {
                assert!(
                    !w.contains(' ')
                        && w.chars()
                            .any(|c| c.is_ascii_digit() || "<>=^×*".contains(c)),
                    "{w}"
                );
                // draw() drops the few unspaced lines, as it drops spaced words.
                assert!(
                    !l.contains(' ')
                        || l.chars()
                            .any(|c| c.is_ascii_digit() || "=×<>^*°²".contains(c)),
                    "{l}"
                );
            }
        }
        assert_eq!(key("7 * 10"), key("7*10"));
        assert_eq!(key("y = 5x + 1"), key("y=5x+1"));
        assert_ne!(key("12 kg"), key("12 g"));
        assert!(renderable("3×4=12 °C", &mut cache));
        assert!(renderable(HELD_BACK, &mut cache));
        assert!(!renderable("a☃", &mut cache));
    }

    #[test]
    fn both_inequality_shapes_have_one_training_target() {
        let id = "inkcommons-numeric-extended-fr";
        let text = "1 ≤ 2 ≥ 0";
        assert_eq!(pen_text(id, text, 0), text);
        assert_eq!(pen_text(id, text, 1), "1 ⩽ 2 ⩾ 0");
        assert_eq!(pen_text("prose", text, 1), text);
        assert_eq!(target(&pen_text(id, text, 1)), text);
        assert_eq!(key("1 ⩽ 2 ⩾ −3"), key("1≤2≥-3"));
    }

    #[test]
    fn extended_register_preserves_the_original_splits() {
        let path = Path::new("../../data/generated").join(format!("m27d-{}", std::process::id()));
        let args = ["--extended", "--out", path.to_str().unwrap()];
        assert!(main(args.into_iter().chain(["--seed", "42"]).map(str::to_owned)).is_err());
        main(args.into_iter().map(str::to_owned)).unwrap();
        let read = |file: &str| fs::read_to_string(path.join(file)).unwrap();
        let extended = texts::check_in(&read("texts-numeric-extended.toml"), &path).unwrap();
        assert!(!path.join("texts-numeric-eval.toml").exists());
        assert!(!path.join("texts-numeric.toml").exists());
        fs::remove_dir_all(&path).unwrap();

        let original = shipped("numeric");
        let mut taken: HashSet<_> = inkcommons_eval::line_prompts::repository()
            .prompts
            .iter()
            .map(|p| key(&p.text))
            .collect();
        for lists in [
            &original,
            &shipped("numeric-eval"),
            &shipped("long-numbers"),
            &texts::check_with(TEXTS, embedded_list).unwrap(),
        ] {
            taken.extend(prompts(lists).iter().map(|t| key(t)));
        }
        let pending = include_str!("../../../data/texts/numeric-pending.txt");
        let mut expected: HashSet<_> = pending
            .lines()
            .skip(1)
            .map(|line| key(line.split_once('\t').unwrap().1))
            .collect();
        assert_eq!(expected.len(), 641);
        assert_eq!(extended.source.len(), 2);
        for (old, new) in original.source.iter().zip(&extended.source) {
            assert_eq!(old.language, new.language);
            for ((split, before), (_, after)) in old.splits().into_iter().zip(new.splits()) {
                for (a, b) in [(&before.words, &after.words), (&before.lines, &after.lines)] {
                    if split != "train" {
                        assert_eq!(a, b);
                        continue;
                    }
                    for t in b.strip_prefix(a.as_slice()).unwrap() {
                        assert_eq!(&target(t), t);
                        assert!(taken.insert(key(t)), "collision {t:?}");
                        assert!(expected.remove(&key(t)), "unexpected prompt {t:?}");
                    }
                }
            }
        }
        assert!(expected.is_empty());
    }
}
