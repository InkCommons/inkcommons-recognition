use runtime_survey::{decode, weights, Line};
use std::{env, fs, time::Instant};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if let [command, left, right] = args.as_slice() {
        if command == "dump" {
            let line = Line::load(&fs::read(left).unwrap());
            let bytes: Vec<_> = line
                .logits()
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect();
            fs::write(right, bytes).unwrap();
            return;
        }
        if command == "compare" {
            let read = |file| {
                let bytes = fs::read(file).unwrap();
                assert_eq!(bytes.len(), runtime_survey::LOGITS * 4);
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
                    .map(f32::from_le_bytes)
                    .collect::<Vec<_>>()
            };
            let reference = read(left);
            let actual = read(right);
            let mut max_error = 0f32;
            for (i, (a, b)) in reference.iter().zip(&actual).enumerate() {
                let error = (a - b).abs();
                assert!(error <= 1e-6, "logit {i}: expected {a}, got {b}");
                max_error = max_error.max(error);
            }
            let tokens = decode(&reference);
            assert_eq!(tokens, decode(&actual));
            println!(
                "{right} max_abs_error={max_error:e} tokens={}",
                tokens.len()
            );
            return;
        }
    }
    if let [command, path] = args.as_slice() {
        assert_eq!(command, "generate");
        fs::write(path, weights()).unwrap();
        return;
    }
    let [path, warmup, count] = args.as_slice() else {
        panic!("expected generate PATH or PATH WARMUP COUNT");
    };
    let line = Line::load(&fs::read(path).unwrap());
    let logits = line.verify();
    let tokens = line.run();
    let mut samples = Vec::with_capacity(count.parse().unwrap());
    for _ in 0..warmup.parse::<usize>().unwrap() {
        assert_eq!(line.run(), tokens);
    }
    for _ in 0..count.parse::<usize>().unwrap() {
        let start = Instant::now();
        let result = line.run();
        samples.push(start.elapsed().as_nanos());
        assert_eq!(result, tokens);
    }
    samples.sort_unstable();
    println!(
        "{logits:08x} {tokens:08x} median_ns={} p90_ns={}",
        samples[samples.len() / 2],
        samples[samples.len() * 9 / 10]
    );
}
