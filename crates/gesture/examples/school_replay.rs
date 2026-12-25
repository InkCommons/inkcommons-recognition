//! Write two synthetic InkML documents and a standalone SMIL comparison.
use inkcommons_gesture::{
    replay::{replay, Placement, Reading, Replay},
    FrenchHand, Settings,
};
use serde_json::json;
use std::{env, fmt::Write, fs, path::Path};

const SEED: u64 = 7;
const SLOWDOWN: f64 = 2.;
const HANDS: [FrenchHand; 2] = [FrenchHand::Ecole, FrenchHand::Eduscol2013B];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [word, dir] = args.as_slice() else {
        return Err("usage: school_replay WORD OUTPUT_DIRECTORY".into());
    };
    if word.contains(char::is_whitespace) {
        return Err("expected one word".into());
    }
    let examples = HANDS.map(|hand| {
        replay(
            Reading::Text(word),
            hand,
            SEED,
            &Settings::default(),
            Placement::default(),
            None,
        )
    });
    let [first, second] = examples;
    let demos = [first?, second?];
    let out = Path::new(dir);
    fs::create_dir_all(out)?;
    for demo in &demos {
        fs::write(out.join(format!("{}.inkml", demo.hand)), &demo.inkml)?;
    }
    fs::write(out.join("school.svg"), svg(&demos))?;
    // Omitted settings resolve to each preset's defaults.
    let mut settings = serde_json::Map::new();
    for hand in HANDS {
        let resolved = Settings::default().resolved_json(hand);
        settings.insert(hand.name().into(), serde_json::from_str(&resolved)?);
    }
    let manifest = json!({
        "word": word, "hands": HANDS.map(FrenchHand::name), "seed": SEED.to_string(),
        "gesture": env!("CARGO_PKG_VERSION"), "profile": 1,
        "cursive": "5861803f2b256c6465c2ac832901d58ab39d5757",
        "pen": "preset", "style": "default", "settings": settings, "svgSlowdown": SLOWDOWN
    });
    fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;
    Ok(())
}

fn svg(demos: &[Replay; 2]) -> String {
    // Shared baseline and scale keep differences in the school forms visible.
    let mut left = 0_f64;
    let mut right = 0_f64;
    let mut top = -0.8_f64;
    let mut bottom = 0.18_f64;
    for p in demos.iter().flat_map(|d| &d.points) {
        left = left.min(p.x);
        right = right.max(p.x);
        top = top.min(p.y);
        bottom = bottom.max(p.y);
    }
    let scale = 158.;
    let width = ((right - left) * scale + 72.).max(320.);
    let height = (bottom - top) * scale + 104.;
    let baseline = 78. - scale * top;
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {} {height}" font-family="sans-serif">
<title>School example · École and Écriture B</title>
<rect width="100%" height="100%" fill="#fffdf7"/>
<path d="M{width} 18 V{}" stroke="#dedbd1"/>
"##,
        width * 2.,
        height - 18.
    );
    for (i, demo) in demos.iter().enumerate() {
        let x = width * i as f64;
        let dx = (width - (right + left) * scale) / 2.;
        writeln!(
            out,
            r##"<g transform="translate({x} 0)">
<text x="24" y="27" fill="#53716e" font-size="13" letter-spacing="1.5">SCHOOL EXAMPLE</text>
<text x="24" y="53" fill="#18354b" font-size="21" font-weight="bold">{}</text>
<path d="M20 {baseline} H{}" stroke="#97bcbf"/>
<path d="M20 {} H{}" stroke="#c7dbdc" stroke-dasharray="4 4"/>
<g fill="none" stroke="#18354b" stroke-width="4" stroke-linecap="round" stroke-linejoin="round">"##,
            demo.hand,
            width - 20.,
            baseline - 0.42 * scale,
            width - 20.
        )
        .unwrap();
        for (j, path) in demo.points.chunk_by(|_, p| p.pen_down != 0).enumerate() {
            let begin = path[0].time_ms * SLOWDOWN;
            let duration = (path.last().unwrap().time_ms * SLOWDOWN - begin).max(1.);
            let mut d = String::from("M");
            for p in path {
                write!(d, "{:.1},{:.1} ", dx + scale * p.x, baseline + scale * p.y).unwrap();
            }
            // One animation per physical stroke. Preserve pauses between them.
            writeln!(out, r##"<path id="p{i}-{j}" d="{d}" pathLength="1" stroke-dasharray="1" stroke-dashoffset="1" visibility="hidden">
<set attributeName="visibility" to="visible" begin="{begin:.2}ms" fill="freeze"/>
<animate attributeName="stroke-dashoffset" to="0" begin="{begin:.2}ms" dur="{duration:.2}ms" fill="freeze"/>
</path>
<circle r="5" fill="#cb4b29" stroke="none" visibility="hidden">
<set attributeName="visibility" to="visible" begin="{begin:.2}ms" dur="{duration:.2}ms"/>
<animateMotion begin="{begin:.2}ms" dur="{duration:.2}ms"><mpath xlink:href="#p{i}-{j}"/></animateMotion>
</circle>"##).unwrap();
        }
        out.push_str("</g></g>\n");
    }
    out.push_str("</svg>\n");
    out
}
