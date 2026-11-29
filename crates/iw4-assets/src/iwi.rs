//! IW4 `.iwi` images (version 8): a 32-byte header, then the mip levels
//! from the smallest to the largest, so the full-size picture is the last
//! bytes of the file.
//!
//! Header: `IWi`, version 8, flags (u32), format (u8), a byte, width,
//! height and depth (u16 each), four file sizes (u32).

use crate::{Error, Image, format};

const HEADER: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 32 bits a pixel, stored B, G, R, A.
    Argb32,
    /// 24 bits a pixel, stored B, G, R.
    Rgb24,
    /// Luminance and alpha, a byte each.
    LumAlpha,
    Alpha,
    Dxt1,
    Dxt3,
    Dxt5,
}

impl Format {
    fn of(code: u8) -> Option<Format> {
        Some(match code {
            1 => Format::Argb32,
            2 => Format::Rgb24,
            3 => Format::LumAlpha,
            4 => Format::Alpha,
            11 => Format::Dxt1,
            12 => Format::Dxt3,
            13 => Format::Dxt5,
            _ => return None,
        })
    }

    /// Bytes of a full-size level.
    fn size(self, w: usize, h: usize) -> usize {
        let blocks = w.div_ceil(4) * h.div_ceil(4);
        match self {
            Format::Argb32 => w * h * 4,
            Format::Rgb24 => w * h * 3,
            Format::LumAlpha => w * h * 2,
            Format::Alpha => w * h,
            Format::Dxt1 => blocks * 8,
            Format::Dxt3 | Format::Dxt5 => blocks * 16,
        }
    }
}

/// Decodes the full-size picture.
pub fn decode(bytes: &[u8]) -> Result<Image, Error> {
    if bytes.len() < HEADER || &bytes[..3] != b"IWi" {
        return format("not an iwi image");
    }
    if bytes[3] != 8 {
        return format(format!("iwi version {}, not MW2's 8", bytes[3]));
    }
    let Some(f) = Format::of(bytes[8]) else {
        return format(format!("iwi format {} is not read", bytes[8]));
    };
    let w = u16::from_le_bytes([bytes[10], bytes[11]]) as usize;
    let h = u16::from_le_bytes([bytes[12], bytes[13]]) as usize;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return format(format!("iwi size {w}x{h}"));
    }
    let n = f.size(w, h);
    if bytes.len() < HEADER + n {
        return format("the iwi image is cut short");
    }
    let level = &bytes[bytes.len() - n..];
    let mut rgba = vec![0u8; w * h * 4];
    match f {
        Format::Argb32 => {
            let pixels = rgba.as_chunks_mut::<4>().0.iter_mut();
            for (o, i) in pixels.zip(level.as_chunks::<4>().0) {
                *o = [i[2], i[1], i[0], i[3]];
            }
        }
        Format::Rgb24 => {
            let pixels = rgba.as_chunks_mut::<4>().0.iter_mut();
            for (o, i) in pixels.zip(level.as_chunks::<3>().0) {
                *o = [i[2], i[1], i[0], 255];
            }
        }
        Format::LumAlpha => {
            let pixels = rgba.as_chunks_mut::<4>().0.iter_mut();
            for (o, i) in pixels.zip(level.as_chunks::<2>().0) {
                *o = [i[0], i[0], i[0], i[1]];
            }
        }
        Format::Alpha => {
            for (o, &a) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(level) {
                *o = [255, 255, 255, a];
            }
        }
        Format::Dxt1 | Format::Dxt3 | Format::Dxt5 => dxt(f, level, w, h, &mut rgba),
    }
    Ok(Image {
        width: w as u32,
        height: h as u32,
        rgba,
    })
}

fn rgb565(c: u16) -> [u32; 3] {
    let r = (c >> 11) as u32 & 31;
    let g = (c >> 5) as u32 & 63;
    let b = c as u32 & 31;
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

fn dxt(f: Format, data: &[u8], w: usize, h: usize, out: &mut [u8]) {
    let size = if f == Format::Dxt1 { 8 } else { 16 };
    let across = w.div_ceil(4);
    for (i, block) in data.chunks_exact(size).enumerate() {
        let (bx, by) = ((i % across) * 4, (i / across) * 4);
        let mut alpha = [255u8; 16];
        let colour = match f {
            Format::Dxt3 => {
                let bits = u64::from_le_bytes(block[..8].try_into().unwrap_or_default());
                for (k, a) in alpha.iter_mut().enumerate() {
                    *a = ((bits >> (4 * k)) & 15) as u8 * 17;
                }
                &block[8..]
            }
            Format::Dxt5 => {
                let (a0, a1) = (block[0] as u32, block[1] as u32);
                let mut table = [a0, a1, 0, 0, 0, 0, 0, 255];
                if a0 > a1 {
                    for k in 0..6 {
                        table[2 + k] = ((6 - k as u32) * a0 + (k as u32 + 1) * a1) / 7;
                    }
                } else {
                    for k in 0..4 {
                        table[2 + k] = ((4 - k as u32) * a0 + (k as u32 + 1) * a1) / 5;
                    }
                    table[6] = 0;
                }
                let mut b = [0u8; 8];
                b[..6].copy_from_slice(&block[2..8]);
                let bits = u64::from_le_bytes(b);
                for (k, a) in alpha.iter_mut().enumerate() {
                    *a = table[((bits >> (3 * k)) & 7) as usize] as u8;
                }
                &block[8..]
            }
            _ => block,
        };
        let c0 = u16::from_le_bytes([colour[0], colour[1]]);
        let c1 = u16::from_le_bytes([colour[2], colour[3]]);
        let (p0, p1) = (rgb565(c0), rgb565(c1));
        let mix = |a: u32, b: u32, d: u32| -> [u32; 4] {
            let m = |k: usize| (p0[k] * a + p1[k] * b) / d;
            [m(0), m(1), m(2), 255]
        };
        let table: [[u32; 4]; 4] = if c0 > c1 || f != Format::Dxt1 {
            [mix(1, 0, 1), mix(0, 1, 1), mix(2, 1, 3), mix(1, 2, 3)]
        } else {
            [mix(1, 0, 1), mix(0, 1, 1), mix(1, 1, 2), [0, 0, 0, 0]]
        };
        let bits = u32::from_le_bytes([colour[4], colour[5], colour[6], colour[7]]);
        for k in 0..16 {
            let (x, y) = (bx + k % 4, by + k / 4);
            if x >= w || y >= h {
                continue;
            }
            let c = table[((bits >> (2 * k)) & 3) as usize];
            let o = (y * w + x) * 4;
            out[o] = c[0] as u8;
            out[o + 1] = c[1] as u8;
            out[o + 2] = c[2] as u8;
            out[o + 3] = (c[3] * alpha[k] as u32 / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(format: u8, w: u16, h: u16) -> Vec<u8> {
        let mut b = b"IWi\x08".to_vec();
        b.extend([0u8; 4]);
        b.push(format);
        b.push(0);
        b.extend(w.to_le_bytes());
        b.extend(h.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend([0u8; 16]);
        b
    }

    #[test]
    fn argb_takes_the_last_level() {
        let mut b = header(1, 1, 1);
        b.extend([9, 9, 9, 9]); // a smaller level first (never read)
        b.extend([10, 20, 30, 40]);
        let img = decode(&b).unwrap();
        assert_eq!(img.rgba, vec![30, 20, 10, 40]);
    }

    #[test]
    fn dxt1_block() {
        // Pure red and pure blue ends, every pixel index 0 except the last
        // (index 1).
        let mut b = header(11, 4, 4);
        b.extend(0xf800u16.to_le_bytes());
        b.extend(0x001fu16.to_le_bytes());
        b.extend((1u32 << 30).to_le_bytes());
        let img = decode(&b).unwrap();
        assert_eq!(&img.rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(&img.rgba[60..], &[0, 0, 255, 255]);
    }

    #[test]
    fn dxt5_alpha() {
        let mut b = header(13, 4, 4);
        // Alpha ends 255 and 0, all pixels index 1 (0) but the first (0: 255).
        b.extend([255, 0]);
        let bits: u64 = (0..16).skip(1).map(|k| 1u64 << (3 * k)).sum();
        b.extend(&bits.to_le_bytes()[..6]);
        b.extend(0xffffu16.to_le_bytes());
        b.extend(0xffffu16.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        let img = decode(&b).unwrap();
        assert_eq!(img.rgba[3], 255);
        assert_eq!(img.rgba[7], 0);
        assert_eq!(&img.rgba[..3], &[255, 255, 255]);
    }

    #[test]
    fn rejects_other_files() {
        assert!(decode(b"RIFF....").is_err());
        assert!(decode(&header(99, 4, 4)).is_err());
    }
}
