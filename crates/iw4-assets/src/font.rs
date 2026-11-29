//! IW4 fonts (`fonts/hudBigFont` and the others) as written in a zone:
//! the font's header, its name, then its glyphs, 24 bytes each: the
//! character (u16), the offset from the pen (x0, y0: i8, y0 up from the
//! baseline, negative above it), the advance (u8), the size in atlas
//! pixels (u8 width, u8 height), a pad byte, and the glyph's place in the
//! atlas picture (s0, t0, s1, t1: f32). The header ends with the pixel
//! height (i32) 32 bytes and the glyph count (i32) 28 bytes before the name.
//! The atlas is a picture of its own (`gamefonts_pc`).

use crate::{Error, format};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub letter: u16,
    pub x0: i8,
    pub y0: i8,
    pub advance: u8,
    pub width: u8,
    pub height: u8,
    pub uv: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub name: String,
    pub pixel_height: i32,
    pub glyphs: Vec<Glyph>,
}

const GLYPH: usize = 24;

/// Finds the font of this name (such as `fonts/hudBigFont`) in a zone.
pub fn find(zone: &[u8], name: &str) -> Result<Font, Error> {
    let mut key = name.as_bytes().to_vec();
    key.push(0);
    let mut from = 0;
    while let Some(p) = zone[from..].windows(key.len()).position(|w| w == key) {
        let at = from + p;
        from = at + 1;
        if at < 32 {
            continue;
        }
        let i32_at =
            |k: usize| i32::from_le_bytes([zone[k], zone[k + 1], zone[k + 2], zone[k + 3]]);
        let (height, count) = (i32_at(at - 32), i32_at(at - 28));
        if !(4..=256).contains(&height) || !(1..=4096).contains(&count) {
            continue;
        }
        let start = at + key.len();
        let end = start + count as usize * GLYPH;
        if end > zone.len() {
            continue;
        }
        let glyphs: Vec<Glyph> = zone[start..end]
            .as_chunks::<GLYPH>()
            .0
            .iter()
            .map(|g| {
                let f = |k: usize| f32::from_le_bytes([g[k], g[k + 1], g[k + 2], g[k + 3]]);
                Glyph {
                    letter: u16::from_le_bytes([g[0], g[1]]),
                    x0: g[2] as i8,
                    y0: g[3] as i8,
                    advance: g[4],
                    width: g[5],
                    height: g[6],
                    uv: [f(8), f(12), f(16), f(20)],
                }
            })
            .collect();
        // A real glyph table: places inside the atlas.
        if glyphs
            .iter()
            .all(|g| g.uv.iter().all(|v| (-0.01..=1.01).contains(v)))
        {
            return Ok(Font {
                name: name.to_owned(),
                pixel_height: height,
                glyphs,
            });
        }
    }
    format(format!("no font {name} in the zone"))
}

impl Font {
    /// The font as the mod keeps it: height, count, then the glyphs (the
    /// zone's layout).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(8 + self.glyphs.len() * GLYPH);
        b.extend(self.pixel_height.to_le_bytes());
        b.extend((self.glyphs.len() as u32).to_le_bytes());
        for g in &self.glyphs {
            b.extend(g.letter.to_le_bytes());
            b.extend([g.x0 as u8, g.y0 as u8, g.advance, g.width, g.height, 0]);
            for v in g.uv {
                b.extend(v.to_le_bytes());
            }
        }
        b
    }

    pub fn from_bytes(name: &str, b: &[u8]) -> Option<Font> {
        if b.len() < 8 {
            return None;
        }
        let height = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let count = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
        let body = b.get(8..8 + count * GLYPH)?;
        let glyphs = body
            .as_chunks::<GLYPH>()
            .0
            .iter()
            .map(|g| {
                let f = |k: usize| f32::from_le_bytes([g[k], g[k + 1], g[k + 2], g[k + 3]]);
                Glyph {
                    letter: u16::from_le_bytes([g[0], g[1]]),
                    x0: g[2] as i8,
                    y0: g[3] as i8,
                    advance: g[4],
                    width: g[5],
                    height: g[6],
                    uv: [f(8), f(12), f(16), f(20)],
                }
            })
            .collect();
        Some(Font {
            name: name.to_owned(),
            pixel_height: height,
            glyphs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> Vec<u8> {
        let mut z = vec![0xeeu8; 64];
        z.extend([0xff; 8]);
        z.extend(30i32.to_le_bytes());
        z.extend(2i32.to_le_bytes());
        z.extend([0x11; 16]);
        z.extend([0xff; 8]);
        z.extend(b"fonts/test\0");
        let f = Font {
            name: String::new(),
            pixel_height: 0,
            glyphs: vec![
                Glyph {
                    letter: 0x41,
                    x0: 1,
                    y0: -20,
                    advance: 18,
                    width: 16,
                    height: 20,
                    uv: [0.1, 0.2, 0.3, 0.4],
                },
                Glyph {
                    letter: 0x42,
                    x0: 0,
                    y0: -21,
                    advance: 17,
                    width: 15,
                    height: 21,
                    uv: [0.5, 0.5, 0.6, 0.6],
                },
            ],
        };
        z.extend(&f.to_bytes()[8..]);
        z
    }

    #[test]
    fn finds_a_font() {
        let f = find(&zone(), "fonts/test").unwrap();
        assert_eq!(f.pixel_height, 30);
        assert_eq!(f.glyphs.len(), 2);
        assert_eq!(f.glyphs[1].letter, 0x42);
        assert_eq!(f.glyphs[0].y0, -20);
        assert_eq!(Font::from_bytes("fonts/test", &f.to_bytes()).unwrap(), f);
        assert!(find(&zone(), "fonts/none").is_err());
    }
}
