//! Regenerate the three deterministic, synthetic InkML fixtures.
use inkcommons_cursive::{export_inkml, layout_french_hand, FrenchHand, FrenchStyle};
use std::path::Path;

fn main() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../eval/fixtures");
    std::fs::create_dir_all(&out).expect("create eval/fixtures");
    for (text, hand, language, slug) in [
        ("bonjour", FrenchHand::Ecole, "fr", "bonjour"),
        ("été", FrenchHand::Connected, "fr", "ete"),
        ("Hello world", FrenchHand::Everyday, "en", "hello-world"),
    ] {
        let seed = 7;
        let points = layout_french_hand(text, seed, &hand.pen(), &FrenchStyle::default(), hand)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let document = export_inkml(text, &points, hand.name(), seed, language)
            .expect("valid synthetic profile");
        let path = out.join(format!("{}-{slug}.inkml", hand.name()));
        std::fs::write(&path, document).expect("write fixture");
        println!("{}", path.display());
    }
}
