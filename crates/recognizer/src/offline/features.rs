//! Input is an upright RGB8 line, at roughly 14 pixels per x-height.
//! Estimate the paper locally so a shadow does not look like a stroke.

pub fn image_features(
    rgb: &[u8],
    width: usize,
    height: usize,
) -> Result<Vec<[f32; 64]>, &'static str> {
    if !(1..=4096).contains(&width)
        || !(1..=512).contains(&height)
        || rgb.len() != 3 * width * height
    {
        return Err("expected a packed RGB8 line up to 4096 by 512");
    }
    let stride = width.div_ceil(24);
    let tile = |x: usize, y: usize| y / 24 * stride + x / 24;
    let mut paper = vec![1u16; stride * height.div_ceil(24)];
    let intensity = |p: &[u8]| u16::from(p[0]) + u16::from(p[1]);
    for (y, row) in rgb.chunks_exact(3 * width).enumerate() {
        for (x, p) in row.chunks_exact(3).enumerate() {
            let peak = &mut paper[tile(x, y)];
            *peak = (*peak).max(intensity(p));
        }
    }

    // Fit a centreline by weighted least squares. Refine it with a narrower
    // window to limit the influence of ascenders, descenders and ruling.
    // Recompute coverage to avoid a full-size floating point image in Wasm.
    let coverage = |x: usize, y: usize, p: &[u8]| {
        let light = f64::from(intensity(p)) / f64::from(paper[tile(x, y)]);
        ((0.62 - light) * 3.).clamp(0., 1.)
    };
    let (mut slope, mut intercept) = (0., 0.);
    for pass in 0..2 {
        let (mut mass, mut sx, mut sy, mut sxx, mut sxy) = (0., 0., 0., 0., 0.);
        for (y, row) in rgb.chunks_exact(3 * width).enumerate() {
            for (x, p) in row.chunks_exact(3).enumerate() {
                let pixel = coverage(x, y, p);
                let (x, y) = (x as f64, y as f64);
                if pixel == 0. || (pass == 1 && (y - slope * x - intercept).abs() > 11.) {
                    continue;
                }
                mass += pixel;
                sx += pixel * x;
                sy += pixel * y;
                sxx += pixel * x * x;
                sxy += pixel * x * y;
            }
        }
        if mass > 0. {
            slope = ((sxy - sx * sy / mass) / (sxx - sx * sx / mass).max(1.)).clamp(-0.2, 0.2);
            intercept = (sy - slope * sx) / mass;
        }
    }

    // Preserve horizontal coordinates for v2. Each frame has two columns
    // of 32 vertical bins, pooled over 2x2 pixels in the deskewed strip.
    let mut frames = vec![[0.; 64]; width.div_ceil(4)];
    for x in 0..width {
        let top = (intercept + slope * x as f64).round() as isize - 32;
        for dy in 0..64 {
            let y = (top + dy as isize) as usize;
            if y < height {
                frames[x / 4][32 * (x / 2 % 2) + dy / 2] +=
                    coverage(x, y, &rgb[3 * (y * width + x)..]) as f32 * 0.25;
            }
        }
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_and_right_padding() {
        let mut rgb = vec![255; 5 * 70 * 3];
        for x in 0..5 {
            rgb[3 * (35 * 5 + x)..][..3].fill(0);
        }
        let frames = image_features(&rgb, 5, 70).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0][16], 0.5);
        assert_eq!(frames[0][48], 0.5);
        assert_eq!(frames[1][16], 0.25);
        assert_eq!(frames[1][48], 0.);
        assert!(image_features(&rgb, 4, 70).is_err());
        assert!(image_features(&[], usize::MAX, 0).is_err());
    }
}
