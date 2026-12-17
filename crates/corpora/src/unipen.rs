//! UNIPEN 1.0 labelled components. See docs/datasets/loaders.md.
pub mod plucoll;
use crate::{Corpus, Inputs, Point, Result, Sample};
use serde_json::json;
use std::path::Path;

#[derive(Default, Clone, PartialEq)]
struct Header {
    writer: String,
    language: Option<String>,
    width: Option<f64>,
    height: Option<f64>,
    hz: Option<f64>,
    channels: Vec<String>,
}

struct Component {
    down: bool,
    header: Header,
    points: Vec<Point>,
}

struct Segment {
    unit: String,
    range: String,
    position: usize,
    truth: Option<String>,
}

#[derive(Default)]
struct Set {
    components: Vec<Component>,
    segments: Vec<Segment>,
    elapsed: f64,
}

fn number(s: &str) -> Result<f64> {
    let n: f64 = s.parse()?;
    if !n.is_finite() {
        return Err("non-finite UNIPEN value".into());
    }
    Ok(n)
}

fn positive(s: &str) -> Result<f64> {
    let n = number(s)?;
    if n <= 0. {
        return Err("expected positive dimension or rate".into());
    }
    Ok(n)
}

impl Set {
    fn pen(&mut self, header: &Header, down: bool, data: &str) -> Result<()> {
        // Empty streams (notably a bare .PEN_UP) have no component ordinal.
        if data.is_empty() {
            return Ok(());
        }
        let channels = &header.channels;
        let index = |name| channels.iter().position(|c| c == name);
        let x = index("X").ok_or("missing .COORD X")?;
        let y = index("Y").ok_or("missing .COORD Y")?;
        let t = index("T");
        let p = index("P");
        let values = data
            .split_whitespace()
            .map(number)
            .collect::<Result<Vec<_>>>()?;
        let mut points = Vec::new();
        if values.len() % channels.len() != 0 {
            return Err("incomplete UNIPEN sample".into());
        }
        for row in values.chunks(channels.len()) {
            let ms = if let Some(i) = t {
                row[i]
            } else {
                let ms = self.elapsed;
                self.elapsed += 1000. / header.hz.ok_or("need .POINTS_PER_SECOND or T")?;
                ms
            };
            points.push(Point {
                x: row[x],
                y: row[y],
                ms,
                pressure: p.map(|i| row[i]),
            });
        }
        self.components.push(Component {
            down,
            header: header.clone(),
            points,
        });
        Ok(())
    }

    fn segment(&mut self, data: &str) -> Result<()> {
        let (fields, truth) = match data.find('"') {
            Some(i) => (
                &data[..i],
                Some(serde_json::from_str::<String>(
                    &data[i..].replace('\t', " "),
                )?),
            ),
            None => (data, None),
        };
        let mut fields = fields.split_whitespace();
        let unit = fields
            .next()
            .ok_or("missing .SEGMENT type")?
            .to_ascii_lowercase();
        let range = fields.next().unwrap_or("?").to_owned();
        if !matches!(fields.next(), None | Some("?" | "BAD" | "OK" | "GOOD"))
            || fields.next().is_some()
        {
            return Err("invalid .SEGMENT fields".into());
        }
        self.segments.push(Segment {
            unit,
            range,
            position: self.components.len(),
            truth,
        });
        Ok(())
    }

    fn emit(&self, corpus: &mut Corpus) -> Result<()> {
        let mut labelled = false;
        for (i, s) in self.segments.iter().enumerate() {
            let Some(truth) = &s.truth else {
                continue;
            };
            let implicit;
            let range = if s.range == "?" {
                let end = self.segments[i + 1..]
                    .iter()
                    .find(|other| other.unit == s.unit)
                    .map_or(self.components.len(), |other| other.position);
                if s.position >= end {
                    return Err("ambiguous implicit .SEGMENT".into());
                }
                implicit = format!("{}-{}", s.position, end - 1);
                &implicit
            } else {
                &s.range
            };
            let (header, strokes) = self.select(range)?;
            corpus.emit(Sample {
                writer: &header.writer,
                form: None,
                language: header.language.as_deref(),
                truth,
                unit: &s.unit,
                strokes,
                metadata: json!({"x_dim":header.width,"y_dim":header.height,
                    "points_per_second":header.hz,"coord":header.channels,
                    "time":if header.channels.iter().any(|c|c=="T") {"ms"} else {"sample rate"}}),
            })?;
            labelled = true;
        }
        if !labelled && self.components.iter().any(|c| c.down) {
            return Err("UNIPEN set has no labelled segments".into());
        }
        Ok(())
    }

    // Ranges count nonempty up AND down components. Endpoints are inclusive.
    fn select(&self, range: &str) -> Result<(&Header, Vec<&[Point]>)> {
        let mut header = None;
        let mut strokes = Vec::new();
        for part in range.split(',') {
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            let (start, from) = endpoint(a)?;
            let (end, to) = endpoint(b)?;
            let components = self
                .components
                .get(start..=end)
                .filter(|s| !s.is_empty())
                .ok_or("invalid component range")?;
            for (i, c) in components.iter().enumerate() {
                let first = if i == 0 { from.unwrap_or(0) } else { 0 };
                let last = c.points.len() - 1;
                let last = if i + 1 == components.len() {
                    to.unwrap_or(last)
                } else {
                    last
                };
                let points = c
                    .points
                    .get(first..=last)
                    .filter(|s| !s.is_empty())
                    .ok_or("invalid point range")?;
                if c.down {
                    if header.is_some_and(|h| h != &c.header) {
                        return Err("segment crosses writers or capture settings".into());
                    }
                    header = Some(&c.header);
                    strokes.push(points);
                }
            }
        }
        Ok((header.ok_or("segment has no pen-down ink")?, strokes))
    }
}

fn endpoint(s: &str) -> Result<(usize, Option<usize>)> {
    Ok(match s.split_once(':') {
        Some((a, b)) => (a.parse()?, Some(b.parse()?)),
        None => (s.parse()?, None),
    })
}

fn directives(text: &str) -> Result<Vec<(&str, String)>> {
    let mut entries: Vec<(&str, String)> = Vec::new();
    for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if line
            .strip_prefix('.')
            .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_alphabetic()))
        {
            let (key, data) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            entries.push((key, data.trim().into()));
        } else {
            let (_, data) = entries.last_mut().ok_or("expected UNIPEN directive")?;
            if !data.is_empty() {
                data.push(' ');
            }
            data.push_str(line);
        }
    }
    Ok(entries)
}

#[derive(Default)]
struct File {
    nluk: bool,
    header: Header,
    set: Set,
}

impl File {
    fn parse(
        &mut self,
        path: &Path,
        inputs: &mut Inputs,
        corpus: &mut Corpus,
        included: bool,
    ) -> Result<()> {
        let text = inputs.read(path)?;
        for (key, data) in directives(&text)? {
            let h = &mut self.header;
            match key {
                ".INCLUDE" => {
                    if included {
                        return Err("nested .INCLUDE".into());
                    }
                    let name = data.trim_matches('"');
                    let local = path.parent().unwrap().join(name);
                    let include = if inputs.has(&local) {
                        local
                    } else if inputs.has(name) {
                        name.into()
                    } else {
                        let files = inputs.paths("inc");
                        let mut matches = files
                            .iter()
                            .filter(|p| p.file_name() == Some(name.as_ref()));
                        let file = matches.next().ok_or("missing .INCLUDE")?;
                        if matches.next().is_some() {
                            return Err("ambiguous .INCLUDE".into());
                        }
                        file.clone()
                    };
                    self.parse(&include, inputs, corpus, true)?;
                }
                ".VERSION" if data != "1.0" => return Err("unsupported UNIPEN version".into()),
                ".START_SET" => {
                    if self.nluk && !self.set.components.is_empty() {
                        return Err("unexpected second PluColl set".into());
                    }
                    self.set.emit(corpus)?;
                    self.set = Set::default();
                }
                ".WRITER_ID" => h.writer = data,
                ".LANGUAGE" => h.language = Some(data),
                ".X_DIM" => h.width = Some(positive(&data)?),
                ".Y_DIM" => h.height = Some(positive(&data)?),
                ".POINTS_PER_SECOND" => h.hz = Some(positive(&data)?),
                ".COORD" => {
                    h.channels.clear();
                    for c in data.split_whitespace() {
                        if h.channels.iter().any(|s| s == c) {
                            return Err("duplicate .COORD channel".into());
                        }
                        h.channels.push(c.into());
                    }
                }
                ".DT" => self.set.elapsed += number(&data)?,
                ".PEN_DOWN" | ".PEN_UP" => self.set.pen(h, key == ".PEN_DOWN", &data)?,
                ".SEGMENT" if self.nluk && data.starts_with("CHAR ") => (),
                ".SEGMENT" => self.set.segment(&data)?,
                _ => (), // Documentation, hierarchy and unrelated extensions.
            }
        }
        Ok(())
    }
}

pub fn convert(inputs: &mut Inputs, corpus: &mut Corpus) -> Result<()> {
    for path in inputs.paths("dat") {
        let mut file = File::default();
        file.parse(&path, inputs, corpus, false)?;
        file.set.emit(corpus)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inclusive_subranges_validate_every_endpoint_and_writer() {
        let mut set = Set::default();
        let mut header = Header {
            writer: "a".into(),
            channels: vec!["Y".into(), "T".into(), "X".into()],
            ..Header::default()
        };
        set.pen(&header, true, "3 0 1 4 5 2").unwrap();
        set.pen(&header, true, "8 11 5 6 20 9").unwrap();
        let (_, ink) = set.select("0:1-1:0").unwrap();
        assert_eq!((ink[0].len(), ink[1].len()), (1, 1));
        assert_eq!((ink[0][0].x, ink[1][0].y), (2., 8.));
        header.writer = "b".into();
        set.pen(&header, true, "8 30 9").unwrap();
        for bad in ["0-2", "0:2-1", "1:1-1:0", "1-0", "0,3", "0:0-0:2"] {
            assert!(set.select(bad).is_err(), "{bad}");
        }
        assert!(set.pen(&header, true, "3 5").is_err());
        assert!(set.pen(&header, true, "NaN 5 1").is_err());
        header.channels.pop();
        assert!(set.pen(&header, true, "3 5").is_err());
    }
}
