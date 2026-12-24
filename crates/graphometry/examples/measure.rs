// SPDX-FileCopyrightText: 2026 InkCommons contributors
// SPDX-License-Identifier: MIT

//! Read one local InkML file and write a JSON measurement report to stdout.
use inkcommons_graphometry::{measure_inkml, TimeUnit};
use std::{env, fs, process};

const USAGE: &str = "usage: measure FILE DOCUMENT_ID [--assume-ms | --assume-seconds]";
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or(USAGE)?;
    let id = args.next().ok_or(USAGE)?;
    let unit = match args.next().as_deref() {
        None => None,
        Some("--assume-ms") => Some(TimeUnit::Milliseconds),
        Some("--assume-seconds") => Some(TimeUnit::Seconds),
        Some(_) => return Err(USAGE.into()),
    };
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let xml = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let indexed = measure_inkml(&xml, &id, unit).map_err(|e| format!("invalid input: {e:?}"))?;
    println!(
        "{}",
        serde_json::to_string(&indexed.report).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        process::exit(1);
    }
}
