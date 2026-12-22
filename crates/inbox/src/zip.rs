//! A strict reader for the store-only ZIP dialect of the capture pages
//! (ADR 0019). Untrusted input: nothing is inflated, decrypted or followed.
//! Every entry must be stored, listed once in the central directory, laid out
//! back to back from offset 0, match its CRC and carry an expected name.
use std::collections::BTreeMap;

/// Size limits applied before and while reading an archive.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Largest accepted archive, in bytes.
    pub max_zip: u64,
    /// Largest accepted entry, in bytes.
    pub max_entry: usize,
    /// Largest number of entries.
    pub max_entries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        // The capture pages write at most 64 MiB; one sample is a few hundred KiB.
        Self {
            max_zip: 64 * 1024 * 1024,
            max_entry: 4 * 1024 * 1024,
            max_entries: 5002,
        }
    }
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
    }
    !crc
}

/// A printable, bounded form of an untrusted name for reasons and logs.
pub fn quote(name: &[u8]) -> String {
    let text = String::from_utf8_lossy(&name[..name.len().min(80)]);
    format!("{text:?}")
}

/// Reject absolute paths, drive letters, backslashes and `..` components.
fn traversal(name: &str) -> bool {
    name.starts_with('/')
        || name.contains('\\')
        || name.as_bytes().get(1) == Some(&b':')
        || name.split('/').any(|part| part == ".." || part == ".")
}

/// File names a capture ZIP may hold: a capture's own, or, in a session ZIP
/// (docs/data/session-capture.md), a capture's own inside `run-NN/`.
pub fn expected_name(name: &str) -> bool {
    match name.split_once('/') {
        Some((dir, file)) => {
            dir.strip_prefix("run-")
                .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()))
                && capture_name(file)
        }
        None => capture_name(name),
    }
}

fn capture_name(name: &str) -> bool {
    let numbered = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(".inkml"))
            .is_some_and(|n| (4..=5).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
    };
    matches!(name, "manifest.json" | "refs.tsv")
        || numbered("word-")
        || numbered("formula-")
        || numbered("lines-")
        || numbered("line-")
}

/// Read every entry. Errors are short reasons safe to show to the uploader.
pub fn read(bytes: &[u8], limits: &Limits) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if bytes.len() as u64 > limits.max_zip {
        return Err(format!("ZIP larger than {} bytes", limits.max_zip));
    }
    if bytes.len() < 22 {
        return Err("not a ZIP archive".into());
    }
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    // The page writes no archive comment, so the end record is the last 22 bytes.
    let end = bytes.len() - 22;
    if u32_at(end) != 0x0605_4b50 {
        return Err("not a capture ZIP: end of central directory missing".into());
    }
    let (disk, disk_start, here, count) = (
        u16_at(end + 4),
        u16_at(end + 6),
        u16_at(end + 8),
        u16_at(end + 10),
    );
    let (size, start) = (u32_at(end + 12), u32_at(end + 16));
    if disk != 0 || disk_start != 0 || here != count || u16_at(end + 20) != 0 {
        return Err("multi-part or commented ZIP".into());
    }
    if count == 0xffff || size == 0xffff_ffff || start == 0xffff_ffff {
        return Err("ZIP64 archives are not accepted".into());
    }
    if count > limits.max_entries {
        return Err(format!("more than {} files in the ZIP", limits.max_entries));
    }
    if start.checked_add(size) != Some(end) {
        return Err("central directory does not end at the end record".into());
    }
    let mut files = BTreeMap::new();
    let (mut offset, mut central) = (0usize, start);
    for _ in 0..count {
        if central + 46 > end || u32_at(central) != 0x0201_4b50 {
            return Err("bad central directory entry".into());
        }
        let flags = u16_at(central + 8);
        let method = u16_at(central + 10);
        let crc = u32_at(central + 16);
        let packed = u32_at(central + 20);
        let unpacked = u32_at(central + 24);
        let name_len = u16_at(central + 28);
        let extra_len = u16_at(central + 30);
        let comment_len = u16_at(central + 32);
        let local = u32_at(central + 42);
        let name_end = central + 46 + name_len;
        if name_end + extra_len + comment_len > end {
            return Err("bad central directory entry".into());
        }
        let raw_name = &bytes[central + 46..name_end];
        let name = std::str::from_utf8(raw_name)
            .map_err(|_| format!("file name is not UTF-8: {}", quote(raw_name)))?;
        if name.is_empty() || traversal(name) {
            return Err(format!(
                "path traversal or absolute path: {}",
                quote(raw_name)
            ));
        }
        if !expected_name(name) {
            return Err(format!("unexpected file name: {}", quote(raw_name)));
        }
        if flags & 0x01 != 0 {
            return Err(format!("{name}: encrypted entries are not accepted"));
        }
        if method != 0 || packed != unpacked || flags & 0x08 != 0 {
            return Err(format!(
                "{name}: compressed entry (the capture pages store files uncompressed)"
            ));
        }
        if unpacked > limits.max_entry {
            return Err(format!(
                "{name}: file larger than {} bytes",
                limits.max_entry
            ));
        }
        if local != offset || offset + 30 > start || u32_at(offset) != 0x0403_4b50 {
            return Err(format!("{name}: bad local header"));
        }
        let local_name = u16_at(offset + 26);
        let local_extra = u16_at(offset + 28);
        let data_at = offset + 30 + local_name + local_extra;
        let next = data_at
            .checked_add(unpacked)
            .ok_or_else(|| format!("{name}: bad size"))?;
        if next > start
            || local_name != name_len
            || &bytes[offset + 30..offset + 30 + local_name] != raw_name
            || u16_at(offset + 6) != flags
            || u16_at(offset + 8) != method
            || u32_at(offset + 14) != crc
            || u32_at(offset + 18) != packed
            || u32_at(offset + 22) != unpacked
        {
            return Err(format!("{name}: local header differs from the directory"));
        }
        let data = &bytes[data_at..next];
        if crc32(data) as usize != crc {
            return Err(format!("{name}: CRC mismatch"));
        }
        if files.insert(name.to_string(), data.to_vec()).is_some() {
            return Err(format!("{name}: listed twice"));
        }
        offset = next;
        central = name_end + extra_len + comment_len;
    }
    if offset != start || central != end {
        return Err("unlisted data in the ZIP".into());
    }
    Ok(files)
}

/// Write a store-only ZIP as the capture pages do. Used by tests and fixtures.
pub fn write(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut body, mut directory) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let mut local = vec![0x50, 0x4b, 3, 4, 10, 0, 0, 0, 0, 0, 0x21, 0, 0x21, 0];
        local.extend(crc32(data).to_le_bytes());
        local.extend((data.len() as u32).to_le_bytes());
        local.extend((data.len() as u32).to_le_bytes());
        local.extend((name.len() as u16).to_le_bytes());
        local.extend([0, 0]);
        let mut central = vec![0x50, 0x4b, 1, 2, 10, 0];
        central.extend(&local[4..30]);
        central.extend([0u8; 10]);
        central.extend((body.len() as u32).to_le_bytes());
        central.extend(name.as_bytes());
        body.extend(local);
        body.extend(name.as_bytes());
        body.extend(*data);
        directory.extend(central);
    }
    let start = body.len() as u32;
    let size = directory.len() as u32;
    body.extend(directory);
    body.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
    body.extend((files.len() as u16).to_le_bytes());
    body.extend((files.len() as u16).to_le_bytes());
    body.extend(size.to_le_bytes());
    body.extend(start.to_le_bytes());
    body.extend([0, 0]);
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        write(&[
            ("word-0001.inkml", b"<ink/>"),
            ("refs.tsv", b"word-0001\tx\n"),
            ("manifest.json", b"{}"),
        ])
    }

    #[test]
    fn crc_matches_the_reference_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn a_page_zip_round_trips() {
        let files = read(&sample(), &Limits::default()).unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(files["refs.tsv"], b"word-0001\tx\n");
    }

    #[test]
    fn traversal_and_unknown_names_are_refused() {
        for (name, reason) in [
            ("../manifest.json", "path traversal"),
            ("/etc/passwd", "path traversal"),
            ("a/../refs.tsv", "path traversal"),
            ("C:refs.tsv", "path traversal"),
            ("x\\refs.tsv", "path traversal"),
            ("run.sh", "unexpected file name"),
            ("word-1.inkml", "unexpected file name"),
            ("sub/manifest.json", "unexpected file name"),
        ] {
            let bytes = write(&[(name, b"x"), ("refs.tsv", b""), ("manifest.json", b"{}")]);
            let err = read(&bytes, &Limits::default()).unwrap_err();
            assert!(err.contains(reason), "{name}: {err}");
        }
    }

    #[test]
    fn limits_and_corruption_are_refused() {
        let bytes = sample();
        let tight = Limits {
            max_entry: 4,
            ..Limits::default()
        };
        assert!(read(&bytes, &tight).unwrap_err().contains("larger than"));
        let few = Limits {
            max_entries: 2,
            ..Limits::default()
        };
        assert!(read(&bytes, &few)
            .unwrap_err()
            .contains("more than 2 files"));
        let small = Limits {
            max_zip: 10,
            ..Limits::default()
        };
        assert!(read(&bytes, &small).unwrap_err().contains("ZIP larger"));
        let mut bad = bytes.clone();
        bad[30 + "word-0001.inkml".len()] ^= 1;
        assert!(read(&bad, &Limits::default()).unwrap_err().contains("CRC"));
        assert!(read(&bytes[..bytes.len() - 1], &Limits::default()).is_err());
        // A deflated entry (method 8) is refused, never inflated.
        let mut deflated = bytes.clone();
        deflated[8] = 8;
        let start = bytes.len() - 22 - (46 + 15) - (46 + 8) - (46 + 13);
        deflated[start + 10] = 8;
        assert!(read(&deflated, &Limits::default())
            .unwrap_err()
            .contains("compressed"));
        // Declared size far beyond the data (a classic bomb header).
        let mut huge = bytes.clone();
        huge[start + 24..start + 28].copy_from_slice(&0x7fff_ffffu32.to_le_bytes());
        huge[start + 20..start + 24].copy_from_slice(&0x7fff_ffffu32.to_le_bytes());
        assert!(read(&huge, &Limits::default()).is_err());
        // Garbage before the first entry or between entries is refused.
        let mut shifted = vec![0u8; 4];
        shifted.extend(&bytes);
        assert!(read(&shifted, &Limits::default()).is_err());
    }
}
