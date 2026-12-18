//! M7.6b. Infer a single possible writing history from an upright RGB line.
//! Keep this hypothesis separate from the source image and any captured ink.
mod graph;

use std::fmt::Write;

/// Packed row-major RGB8 at the M7.3 scale (roughly 14 px per x-height).
/// Returns an unlabelled v1 profile. Pixel centres start at (0.5, 0.5).
/// No time or force is known. Abstain on blank or overly complex inputs.
pub fn trace(rgb: &[u8], width: usize, height: usize) -> Result<String, &'static str> {
    if !(1..=4096).contains(&width)
        || !(1..=512).contains(&height)
        || rgb.len() != 3 * width * height
    {
        return Err("expected a packed RGB8 line up to 4096 by 512");
    }
    let stride = width + 2;
    let mut mask = binarise(rgb, width, height);
    let pixels = thin(&mut mask, stride)?;
    let paths = graph::walk(&mask, stride, &pixels)?;
    if paths.is_empty() {
        return Err("no paths");
    }
    // The general InkML writer supplies defaults for T/F. Emit just X/Y
    // here so consumers cannot mistake invented zeros for measurements.
    let mut xml = String::from(
        r#"<ink xmlns="http://www.w3.org/2003/InkML">
  <annotation type="source">inferred graph path M7.6b, image pixels</annotation>
  <annotation type="inkcommons-profile" encoding="application/json">{"version":1,"traceIds":[],"truthSpans":[],"recognition":null}</annotation>
"#,
    );
    for path in paths {
        xml.push_str("  <trace>");
        for (i, p) in path.into_iter().enumerate() {
            if i != 0 {
                xml.push_str(", ");
            }
            write!(xml, "{}.5 {}.5", p % stride - 1, p / stride - 1).unwrap();
        }
        xml.push_str("</trace>\n");
    }
    xml.push_str("</ink>\n");
    Ok(xml)
}

// M7.4 local R+G peak. Pad with white for a complete ring at the edges.
fn binarise(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut mask = vec![0; (w + 2) * (h + 2)];
    let intensity = |p: &[u8]| u16::from(p[0]) + u16::from(p[1]);
    for (j, rows) in rgb.chunks(24 * 3 * w).enumerate() {
        let mut peaks = vec![0; w.div_ceil(24)];
        for row in rows.chunks_exact(3 * w) {
            for (x, p) in row.chunks_exact(3).enumerate() {
                peaks[x / 24] = peaks[x / 24].max(intensity(p));
            }
        }
        for (y, row) in rows.chunks_exact(3 * w).enumerate() {
            for (x, p) in row.chunks_exact(3).enumerate() {
                let i = (24 * j + y + 1) * (w + 2) + x + 1;
                mask[i] = u8::from(100 * intensity(p) < 62 * peaks[x / 24]);
            }
        }
    }
    mask
}

fn ring(i: usize, s: usize) -> [usize; 8] {
    [
        i - s,
        i - s + 1,
        i + 1,
        i + s + 1,
        i + s,
        i + s - 1,
        i - 1,
        i - s - 1,
    ]
}

// Zhang-Suen thinning. Apply each half-pass simultaneously except that
// the last isolated pixel of a disappearing component (e.g. 2x2) survives.
fn thin(mask: &mut [u8], stride: usize) -> Result<Vec<usize>, &'static str> {
    let mut pixels: Vec<_> = (0..mask.len())
        .filter(|&i| mask[i] != 0)
        .take(32769)
        .collect();
    if pixels.len() > 32768 {
        return Err("too many foreground pixels");
    }
    let mut erase = Vec::new();
    for _ in 0..32 {
        let before = pixels.len();
        for second in [false, true] {
            for &i in &pixels {
                let r = ring(i, stride).map(|p| mask[p]);
                let [n, _, e, _, s, _, w, _] = r;
                let corner = if second {
                    n * w * (e + s) == 0
                } else {
                    e * s * (n + w) == 0
                };
                if corner
                    && (2..=6).contains(&r.iter().sum::<u8>())
                    && (0..8).filter(|&k| r[k] < r[(k + 1) % 8]).count() == 1
                {
                    erase.push(i);
                }
            }
            for i in erase.drain(..) {
                if ring(i, stride).iter().any(|&p| mask[p] != 0) {
                    mask[i] = 0;
                }
            }
            pixels.retain(|&i| mask[i] != 0);
        }
        if before == pixels.len() {
            return Ok(pixels);
        }
    }
    Err("thinning did not converge")
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkcommons_inkml::profile;
    use inkcommons_recognizer::{Ink, Point};

    fn recover(rows: &[&str]) -> Ink {
        let rgb: Vec<_> = rows
            .iter()
            .flat_map(|row| row.bytes())
            .flat_map(|c| if c == b'#' { [0; 3] } else { [255; 3] })
            .collect();
        let run = || trace(&rgb, rows[0].len(), rows.len()).unwrap();
        let xml = run();
        assert_eq!(xml, run());
        let (doc, ann) = profile::read(&xml).unwrap();
        assert!(ann.source.unwrap().contains("inferred"));
        assert!(ann.truth.is_none() && ann.truth_spans.is_empty());
        doc.ink
    }

    #[test]
    fn crossing_continues_straight_and_bar_follows_stem() {
        let mut rows = vec!["....#...."; 15];
        rows[4] = "#########";
        let ink = recover(&rows);
        assert_eq!(ink.strokes.len(), 2);
        let stem = &ink.strokes[0].points;
        let bar = &ink.strokes[1].points;
        assert_eq!(stem[0], Point::new(4.5, 0.5));
        assert_eq!(stem[14], Point::new(4.5, 14.5));
        assert_eq!(bar[0], Point::new(0.5, 4.5));
        assert_eq!(bar[8], Point::new(8.5, 4.5));
    }

    #[test]
    fn prunes_spur_but_keeps_cycle_and_small_dot() {
        let ink = recover(&["...#.....###..##", "...#.....#.#..##", "#######..###...."]);
        assert_eq!(ink.strokes.len(), 3);
        assert_eq!(ink.strokes[0].points.len(), 7);
        let cycle = &ink.strokes[1].points;
        assert_eq!(cycle.len(), 9);
        assert_eq!(cycle.first(), cycle.last());
        assert_eq!(ink.strokes[2].points.len(), 1);
    }

    #[test]
    fn thin_diagonal_and_wide_strokes() {
        let ink = recover(&[
            "#...###", ".#..###", "..#.###", "....###", "....###", "....###",
        ]);
        assert_eq!(ink.strokes.len(), 2);
        assert_eq!(ink.strokes[0].points.len(), 3);
        assert!(ink.strokes[1].points.iter().all(|p| p.x == 5.5));
    }

    #[test]
    fn rejects_invalid_and_empty_lines() {
        assert!(trace(&[], usize::MAX, 1).is_err());
        assert!(trace(&[255; 6], 1, 1).is_err());
        assert!(trace(&[255; 6], 2, 1).is_err());
    }
}
