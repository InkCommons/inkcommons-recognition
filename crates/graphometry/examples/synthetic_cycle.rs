// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Synthetic-only end-to-end example; no real corpus or population inference.
use inkcommons_graphometry::empirical::{fit, synthesize, AxisAssumption, Example};
use std::{env, process};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let seed: u64 = args
        .next()
        .ok_or("usage: synthetic_cycle SEED")?
        .parse()
        .map_err(|_| "seed must be an unsigned integer")?;
    if args.next().is_some() {
        return Err("usage: synthetic_cycle SEED".into());
    }
    let xml = include_str!("../../../eval/fixtures/ecole-bonjour.inkml");
    let first = inkcommons_inkml::read(xml).map_err(|e| e.to_string())?.ink;
    // This is a deliberately synthetic control, not a population sample.
    let mut second = first.clone();
    for point in second
        .strokes
        .iter_mut()
        .flat_map(|stroke| &mut stroke.points)
    {
        point.x *= 1.1;
    }
    let examples = [
        Example {
            transcript: "bonjour",
            ink: &first,
        },
        Example {
            transcript: "bonjour",
            ink: &second,
        },
    ];
    let profile = fit(&examples, AxisAssumption::SameUnitAndScale)
        .map_err(|e| format!("fit failed: {e:?}"))?;
    let result = synthesize(&profile, seed).map_err(|e| format!("synthesis failed: {e:?}"))?;
    print!("{}", result.inkml);
    Ok(())
}
fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        process::exit(1);
    }
}
