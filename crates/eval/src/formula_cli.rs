//! `inkrec formula-extract` and `inkrec formula-corpus` (M8.11f).
use inkcommons_eval::formulas;
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// Files under `path` (or `path` itself), sorted for reproducible output.
fn files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut out = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// String values of a JSON value, or only those under `key`.
fn strings(v: &serde_json::Value, key: Option<&str>, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) if key.is_none() => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings(x, key, out)),
        serde_json::Value::Object(o) => {
            for (k, x) in o {
                match key {
                    Some(want) if k == want => strings(x, None, out),
                    _ => strings(x, key, out),
                }
            }
        }
        _ => {}
    }
}

/// Strip TeX comments: `%` to the end of the line, unless escaped.
fn strip_comments(tex: &str) -> String {
    tex.lines()
        .map(|l| {
            let b = l.as_bytes();
            let cut = (0..b.len()).find(|&i| b[i] == b'%' && (i == 0 || b[i - 1] != b'\\'));
            &l[..cut.unwrap_or(l.len())]
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const KINDS: &str = "tex, mathml, jsonl-tex, jsonl-wikitext, jsonl-latex, se-posts";

/// Write one candidate per line, internal line breaks as spaces.
/// Split a stream into lines and decode them: UTF-16LE after a `FF FE`
/// byte order mark, UTF-8 otherwise. A line that does not decode is `None`.
fn decoded_lines(
    mut reader: impl std::io::BufRead,
    mut each: impl FnMut(Option<&str>) -> Result<(), String>,
) -> Result<(), String> {
    let utf16 = reader
        .fill_buf()
        .map_err(|e| e.to_string())?
        .starts_with(&[0xFF, 0xFE]);
    if !utf16 {
        for line in reader.split(b'\n') {
            let line = line.map_err(|e| e.to_string())?;
            each(std::str::from_utf8(&line).ok())?;
        }
        return Ok(());
    }
    reader.consume(2);
    let (mut units, mut odd, mut buf) = (Vec::<u16>::new(), None::<u8>, vec![0u8; 1 << 16]);
    let mut flush = |units: &mut Vec<u16>| -> Result<(), String> {
        let line = String::from_utf16(units).ok();
        units.clear();
        each(line.as_deref())
    };
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            match odd.take() {
                None => odd = Some(b),
                Some(lo) => {
                    let u = u16::from_le_bytes([lo, b]);
                    if u == 0x000A {
                        flush(&mut units)?;
                    } else {
                        units.push(u);
                    }
                }
            }
        }
    }
    if !units.is_empty() {
        flush(&mut units)?;
    }
    Ok(())
}

/// A question-and-answer site dump: one `<row ... Body="..."/>` per line,
/// read from a file or from standard input (`-`), in UTF-8 or UTF-16LE with
/// a byte order mark, and written as it goes. Lines that do not decode or
/// are not well-formed rows are skipped and counted.
fn extract_posts(input: &str, out: &str) -> Result<(), String> {
    let reader: Box<dyn std::io::BufRead> = if input == "-" {
        Box::new(std::io::BufReader::new(std::io::stdin().lock()))
    } else {
        Box::new(std::io::BufReader::new(
            std::fs::File::open(input).map_err(|e| format!("{input}: {e}"))?,
        ))
    };
    let file = std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?;
    let mut w = std::io::BufWriter::new(file);
    let (mut rows, mut skipped, mut count) = (0usize, 0usize, 0usize);
    decoded_lines(reader, |line| {
        let Some(line) = line else {
            skipped += 1;
            return Ok(());
        };
        let line = line.trim();
        if !line.starts_with("<row ") {
            return Ok(());
        }
        let Ok(doc) = roxmltree::Document::parse(line) else {
            skipped += 1;
            return Ok(());
        };
        rows += 1;
        if let Some(body) = doc.root_element().attribute("Body") {
            for f in formulas::html_candidates(body) {
                writeln!(w, "{}", f.replace(['\n', '\r', '\t'], " ")).map_err(|e| e.to_string())?;
                count += 1;
            }
        }
        Ok(())
    })
    .map_err(|e| format!("{input}: {e}"))?;
    w.flush().map_err(|e| e.to_string())?;
    println!("{out}: {count} candidates from {rows} rows, {skipped} lines skipped");
    Ok(())
}

pub fn extract(kind: &str, input: &str, out: &str) -> Result<(), String> {
    if kind == "se-posts" {
        return extract_posts(input, out);
    }
    let mut found = Vec::new();
    for file in files(Path::new(input))? {
        let name = file.display().to_string();
        let open = || -> Result<std::io::BufReader<std::fs::File>, String> {
            Ok(std::io::BufReader::new(
                std::fs::File::open(&file).map_err(|e| format!("{name}: {e}"))?,
            ))
        };
        match kind {
            "tex" => {
                let bytes = std::fs::read(&file).map_err(|e| format!("{name}: {e}"))?;
                let text = strip_comments(&String::from_utf8_lossy(&bytes));
                found.extend(formulas::tex_candidates(&text));
            }
            "mathml" => {
                let text = std::fs::read_to_string(&file).map_err(|e| format!("{name}: {e}"))?;
                found.extend(formulas::mathml_candidates(&text));
            }
            "jsonl-tex" | "jsonl-wikitext" | "jsonl-latex" => {
                for line in open()?.lines() {
                    let line = line.map_err(|e| format!("{name}: {e}"))?;
                    if line.trim().is_empty() {
                        continue;
                    }
                    let v: serde_json::Value =
                        serde_json::from_str(&line).map_err(|e| format!("{name}: {e}"))?;
                    let mut texts = Vec::new();
                    strings(&v, (kind == "jsonl-latex").then_some("latex"), &mut texts);
                    for t in texts {
                        match kind {
                            "jsonl-tex" => found.extend(formulas::tex_candidates(&t)),
                            "jsonl-wikitext" => found.extend(formulas::wikitext_candidates(&t)),
                            _ => found.push(t),
                        }
                    }
                }
            }
            _ => return Err(format!("unknown kind {kind}: {KINDS}")),
        }
    }
    let file = std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?;
    let mut w = std::io::BufWriter::new(file);
    for f in &found {
        writeln!(w, "{}", f.replace(['\n', '\r', '\t'], " ")).map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())?;
    println!("{out}: {} candidates", found.len());
    Ok(())
}

/// Canonical corpus from candidate files, without held-out forms.
pub fn corpus(out: &str, inputs: &[&str], held_out: &[&str], repeats: bool) -> Result<(), String> {
    let mut forms = BTreeSet::new();
    for list in held_out {
        let text = std::fs::read_to_string(list).map_err(|e| format!("{list}: {e}"))?;
        forms.extend(formulas::held_out_forms(&text).map_err(|e| format!("{list}: {e}"))?);
    }
    // Always also every formula of a real prompt list (dev, test, Evaluate).
    forms.extend(inkcommons_eval::heldout::math_formulas().iter().cloned());
    // Stream the candidates: the question-and-answer source alone has tens
    // of millions of lines.
    let mut readers = Vec::new();
    for input in inputs {
        let file = std::fs::File::open(input).map_err(|e| format!("{input}: {e}"))?;
        readers.push((input, std::io::BufReader::new(file)));
    }
    let mut failed = None;
    // Lines that are not valid UTF-8 (a model sample can end inside a
    // character) are read lossily: the canonicaliser then rejects them.
    let lines = readers.into_iter().flat_map(|(input, r)| {
        r.split(b'\n').map(move |l| {
            l.map(|b| String::from_utf8_lossy(&b).into_owned())
                .map_err(|e| format!("{input}: {e}"))
        })
    });
    let lines = lines.map_while(|l| l.map_err(|e| failed = Some(e)).ok());
    let c = formulas::corpus(lines, &forms, repeats);
    if let Some(e) = failed {
        return Err(e);
    }
    let mut text = String::new();
    let kept: Vec<&String> = if repeats {
        c.kept.iter().collect()
    } else {
        c.forms.iter().collect()
    };
    for f in kept {
        text.push_str(f);
        text.push('\n');
    }
    std::fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
    println!(
        "{out}: {} formulas ({} distinct) from {} candidates ({} outside the subset, {} held out in {} \
         distinct forms, {} held-out forms checked), sha256 {}",
        text.lines().count(),
        c.forms.len(),
        c.candidates,
        c.outside_subset,
        c.held_out,
        c.held_out_forms.len(),
        forms.len(),
        crate::sha256(text.as_bytes())
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn utf16_and_utf8_lines_decode_alike() {
        let text = "<posts>\r\n<row Body=\"$x^2$ é\" />\r\n</posts>";
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let read = |bytes: &[u8]| {
            let mut lines = Vec::new();
            super::decoded_lines(bytes, |l| {
                lines.push(l.map(str::to_string));
                Ok(())
            })
            .unwrap();
            lines
        };
        assert_eq!(read(&utf16), read(text.as_bytes()));
        assert_eq!(
            read(&utf16)[1].as_deref(),
            Some("<row Body=\"$x^2$ é\" />\r")
        );
        assert_eq!(read(&[0xFF, 0xFE, 0x00, 0xD8, 0x0A, 0x00]), [None]);
    }
}
