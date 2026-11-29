//! IW4 fast files (`.ff`) and the loaded sounds inside them.
//!
//! A fast file starts with `IWffu100` (plain) or `IWff0100` (signed), the
//! version (0x114 on PC), a byte and a file time: 0x15 bytes. A plain file's
//! zlib stream follows at once. A signed file has 0x4000 bytes of
//! authentication first, and its zlib stream is cut into 2 MiB pieces with
//! a 0x2000-byte hash block after each.
//!
//! Inside the zone, a loaded sound written in place is its WAVEFORMATEX,
//! its data length, two pointers written as -2 and -1 (`fe ff ff ff ff ff
//! ff ff`), then its name and its 16-bit PCM samples. [`loaded_sounds`]
//! finds them by that shape.

use crate::{Error, Wave, format};
use std::io::{self, BufReader, Read, Seek, SeekFrom};

const HEADER: u64 = 0x15;
const SIGNED_START: u64 = 0x4015;
const PIECE: u64 = 0x20_0000;
const HASHES: u64 = 0x2000;

/// The zone stream of a fast file, decompressed as it is read.
pub fn open<R: Read + Seek>(mut file: R) -> Result<impl Read, Error> {
    let mut head = [0u8; 12];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut head)?;
    let signed = match &head[..8] {
        b"IWffu100" => false,
        b"IWff0100" => true,
        _ => return format("not an IW4 fast file"),
    };
    let version = u32::from_le_bytes([head[8], head[9], head[10], head[11]]);
    if version != 0x114 {
        return format(format!(
            "fast file version {version:#x}, not MW2 PC's 0x114"
        ));
    }
    let start = if signed { SIGNED_START } else { HEADER };
    file.seek(SeekFrom::Start(start))?;
    let pieces = Pieces {
        file,
        left: if signed { PIECE } else { u64::MAX },
        signed,
    };
    Ok(flate2::bufread::ZlibDecoder::new(BufReader::with_capacity(
        1 << 20,
        pieces,
    )))
}

/// The compressed bytes with the hash blocks of a signed file left out.
struct Pieces<R> {
    file: R,
    left: u64,
    signed: bool,
}

impl<R: Read + Seek> Read for Pieces<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            self.file.seek(SeekFrom::Current(HASHES as i64))?;
            self.left = PIECE;
        }
        let take = (buf.len() as u64).min(self.left) as usize;
        let n = self.file.read(&mut buf[..take])?;
        if self.signed {
            self.left -= n as u64;
        }
        Ok(n)
    }
}

const MARK: [u8; 8] = [0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
/// Bytes before the mark that belong to the sound: WAVEFORMATEX (16), two
/// words, the data length and five zero words.
const BEFORE: usize = 48;
const NAME_MAX: usize = 255;
const CHUNK: usize = 4 << 20;
const DATA_MAX: usize = 64 << 20;

/// Finds these loaded sounds in a zone stream, by their names there (such as
/// `weapons/m4/weap_m4_slst_1c4.wav`). `take` gets each one the first time
/// it is met and returns whether to go on; the search ends when all are
/// found. The names not found are returned.
pub fn loaded_sounds<'a>(
    mut zone: impl Read,
    names: &[&'a str],
    mut take: impl FnMut(&str, Wave) -> bool,
) -> Result<Vec<&'a str>, Error> {
    let mut left: Vec<&'a str> = names.to_vec();
    left.sort_unstable();
    left.dedup();
    if left.is_empty() {
        return Ok(left);
    }
    let mut buf: Vec<u8> = Vec::with_capacity(CHUNK * 2);
    let mut at = 0usize;
    let mut end = false;
    // Reads more onto the buffer; false at the end of the stream.
    let mut more = |buf: &mut Vec<u8>, end: &mut bool| -> Result<bool, Error> {
        if *end {
            return Ok(false);
        }
        let old = buf.len();
        buf.resize(old + CHUNK, 0);
        let mut got = 0;
        while got < CHUNK {
            let n = zone.read(&mut buf[old + got..])?;
            if n == 0 {
                *end = true;
                break;
            }
            got += n;
        }
        buf.truncate(old + got);
        Ok(got > 0)
    };
    loop {
        // Drop what is behind, keeping what a record before `at` may need.
        if at > CHUNK {
            let cut = at - (BEFORE + MARK.len());
            buf.drain(..cut);
            at -= cut;
        }
        // Look for the next mark with room for the name after it.
        let found = buf[at..]
            .windows(MARK.len())
            .position(|w| w == MARK)
            .map(|p| at + p);
        let Some(m) = found else {
            // Keep the tail where a mark (and what comes before) may start.
            let keep = buf.len().saturating_sub(BEFORE + MARK.len());
            buf.drain(..keep);
            at = buf.len().saturating_sub(MARK.len() - 1);
            if !more(&mut buf, &mut end)? {
                return Ok(left);
            }
            continue;
        };
        if m < BEFORE {
            at = m + 1;
            continue;
        }
        let name_at = m + MARK.len();
        if buf.len() < name_at + NAME_MAX + 1 && !end {
            more(&mut buf, &mut end)?;
            continue;
        }
        at = m + 1;
        let Some(len) = buf[name_at..(name_at + NAME_MAX + 1).min(buf.len())]
            .iter()
            .position(|&b| b == 0)
        else {
            continue;
        };
        let Ok(name) = std::str::from_utf8(&buf[name_at..name_at + len]) else {
            continue;
        };
        if len < 5 || !name.is_ascii() || !name.ends_with(".wav") {
            continue;
        }
        let head = &buf[m - BEFORE..m];
        let u16_at = |k: usize| u16::from_le_bytes([head[k], head[k + 1]]);
        let u32_at =
            |k: usize| u32::from_le_bytes([head[k], head[k + 1], head[k + 2], head[k + 3]]);
        let (tag, channels, rate, align, bits) =
            (u16_at(0), u16_at(2), u32_at(4), u16_at(12), u16_at(14));
        let data_len = u32_at(24) as usize;
        if tag != 1
            || !(1..=2).contains(&channels)
            || bits != 16
            || align != channels * 2
            || !(4000..=96000).contains(&rate)
            || data_len > DATA_MAX
        {
            continue;
        }
        let name = name.to_owned();
        let data_at = name_at + len + 1;
        at = data_at;
        let Ok(k) = left.binary_search(&name.as_str()) else {
            // Its samples hold no records: skip them when they are here.
            if data_at + data_len <= buf.len() {
                at = data_at + data_len;
            }
            continue;
        };
        left.remove(k);
        while buf.len() < data_at + data_len {
            if !more(&mut buf, &mut end)? {
                return format(format!("{name} is cut short"));
            }
        }
        let wave = Wave::from_pcm16(channels, rate, &buf[data_at..data_at + data_len]);
        at = data_at + data_len;
        if !take(&name, wave) || left.is_empty() {
            return Ok(left);
        }
    }
}

/// The zone's first `len` bytes (fewer when it is shorter).
pub fn head(mut zone: impl Read, len: usize) -> Result<Vec<u8>, Error> {
    let mut buf = vec![0u8; len];
    let mut got = 0;
    while got < len {
        let n = zone.read(&mut buf[got..])?;
        if n == 0 {
            break;
        }
        got += n;
    }
    buf.truncate(got);
    Ok(buf)
}

/// The zone bytes around the first place `marker` is found: up to `before`
/// bytes ahead of it and `after` bytes from it. None when it is not there.
pub fn region(
    mut zone: impl Read,
    marker: &[u8],
    before: usize,
    after: usize,
) -> Result<Option<Vec<u8>>, Error> {
    let mut buf: Vec<u8> = Vec::new();
    let mut from = 0usize;
    let mut found: Option<usize> = None;
    loop {
        if found.is_none() {
            found = buf[from..]
                .windows(marker.len())
                .position(|w| w == marker)
                .map(|p| from + p);
        }
        if let Some(m) = found
            && buf.len() >= m + after
        {
            return Ok(Some(buf[m.saturating_sub(before)..m + after].to_vec()));
        }
        if found.is_none() {
            // Keep what may come before the marker, and a marker cut in two.
            let keep = before + marker.len();
            if buf.len() > keep {
                buf.drain(..buf.len() - keep);
            }
            from = buf.len().saturating_sub(marker.len() - 1);
        }
        let old = buf.len();
        buf.resize(old + CHUNK, 0);
        let mut got = 0;
        while got < CHUNK {
            let n = zone.read(&mut buf[old + got..])?;
            if n == 0 {
                break;
            }
            got += n;
        }
        buf.truncate(old + got);
        if got == 0 {
            return Ok(found.map(|m| buf[m.saturating_sub(before)..].to_vec()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    /// A made-up loaded sound record as it sits in a zone.
    fn record(name: &str, channels: u16, samples: &[i16]) -> Vec<u8> {
        let mut r = Vec::new();
        let rate = 44100u32;
        r.extend(1u16.to_le_bytes());
        r.extend(channels.to_le_bytes());
        r.extend(rate.to_le_bytes());
        r.extend((rate * channels as u32 * 2).to_le_bytes());
        r.extend((channels * 2).to_le_bytes());
        r.extend(16u16.to_le_bytes());
        r.extend([0x64, 0x61, 0, 0, 0x2c, 0, 0, 0]);
        r.extend(((samples.len() * 2) as u32).to_le_bytes());
        r.extend([0u8; 20]);
        r.extend(MARK);
        r.extend(name.as_bytes());
        r.push(0);
        for s in samples {
            r.extend(s.to_le_bytes());
        }
        r
    }

    fn zone() -> Vec<u8> {
        let mut z = vec![0x11u8; 300];
        z.extend(record("a/one.wav", 1, &[1, 2, 3]));
        z.extend([0xff; 12]);
        z.extend(record("b/two.wav", 2, &[-5, 5, -6, 6]));
        // A mark that is not a sound (a name that is not a wav).
        z.extend([0u8; 48]);
        z.extend(MARK);
        z.extend(b"not_a_sound\0");
        z
    }

    #[test]
    fn finds_wanted_sounds() {
        let mut got = Vec::new();
        let missing = loaded_sounds(Cursor::new(zone()), &["b/two.wav", "c/none.wav"], |n, w| {
            got.push((n.to_owned(), w));
            true
        })
        .unwrap();
        assert_eq!(missing, ["c/none.wav"]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "b/two.wav");
        assert_eq!(
            got[0].1,
            Wave {
                channels: 2,
                rate: 44100,
                samples: vec![-5, 5, -6, 6]
            }
        );
    }

    fn zlib(bytes: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(bytes).unwrap();
        e.finish().unwrap()
    }

    #[test]
    fn region_around_a_marker() {
        let mut z = vec![1u8; 5000];
        z.extend(b"marker_here ");
        z.extend([2u8; 3000]);
        let r = region(Cursor::new(z.clone()), b"marker_here ", 100, 500)
            .unwrap()
            .unwrap();
        assert_eq!(r.len(), 600);
        assert_eq!(&r[100..111], b"marker_here");
        assert!(r[..100].iter().all(|&b| b == 1));
        // Near the end: what is there.
        let r = region(Cursor::new(z.clone()), b"marker_here ", 100, 1 << 20)
            .unwrap()
            .unwrap();
        assert_eq!(r.len(), 100 + 12 + 3000);
        assert!(region(Cursor::new(z), b"absent", 10, 10).unwrap().is_none());
    }

    #[test]
    fn plain_fast_file() {
        let mut ff = b"IWffu100".to_vec();
        ff.extend(0x114u32.to_le_bytes());
        ff.extend([0u8; 9]);
        ff.extend(zlib(&zone()));
        let mut out = Vec::new();
        open(Cursor::new(ff))
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, zone());
    }

    #[test]
    fn signed_fast_file_skips_hash_blocks() {
        // Enough incompressible-ish bytes that the stream spans pieces.
        let mut seed = 0x1234_5678u32;
        let data: Vec<u8> = (0..(5 << 20))
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as u8
            })
            .collect();
        let packed = zlib(&data);
        assert!(packed.len() as u64 > PIECE * 2);
        let mut ff = b"IWff0100".to_vec();
        ff.extend(0x114u32.to_le_bytes());
        ff.resize(SIGNED_START as usize, 0xaa);
        for piece in packed.chunks(PIECE as usize) {
            ff.extend(piece);
            ff.extend([0xcc; HASHES as usize]);
        }
        let mut out = Vec::new();
        open(Cursor::new(ff))
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, data);
    }
}
