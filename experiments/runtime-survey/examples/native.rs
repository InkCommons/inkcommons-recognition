use runtime_survey::{weights, Line};
use std::{env, fs, time::Instant};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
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
