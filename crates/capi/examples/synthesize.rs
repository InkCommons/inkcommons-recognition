//! Print the InkML that `inkcommons_synthesize` returns for one request:
//!
//! ```text
//! cargo run -p inkcommons-capi --example synthesize -- TEXT HAND SEED [LANGUAGE [LINE_WIDTH]]
//! ```
//!
//! Hosts compare their synthesis with this output (parity fixtures).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [text, hand, seed, rest @ ..] = args.as_slice() else {
        eprintln!("usage: synthesize TEXT HAND SEED [LANGUAGE [LINE_WIDTH]]");
        std::process::exit(2);
    };
    let mut request = serde_json::json!({
        "version": 1,
        "text": text,
        "hand": hand,
        "seed": seed.parse::<u64>().expect("seed"),
    });
    if let Some(language) = rest.first() {
        request["language"] = language.as_str().into();
    }
    if let Some(width) = rest.get(1) {
        request["lineWidth"] = width.parse::<usize>().expect("line width").into();
    }
    let bytes = serde_json::to_vec(&request).unwrap();
    match inkcommons::synthesize_json(&bytes) {
        Ok(reply) => {
            let reply: serde_json::Value = serde_json::from_slice(&reply).unwrap();
            print!("{}", reply["inkml"].as_str().unwrap());
        }
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
}
