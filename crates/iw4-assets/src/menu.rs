//! The windows of IW4 menus as written in a zone: where MW2's own HUD
//! (`ui_mp/hud_720`: `scorebar_hd`, `weaponbar_hd`, `dpad_hd`, `xpbar_hd`,
//! `minimap_fullscreen`) puts each of its items.
//!
//! Every menu and item starts with a window: its name pointer, its
//! rectangle (x, y, w, h as f32, then the horizontal and vertical alignment
//! as bytes and two pad bytes), the same rectangle before the menu's own
//! offset, then (from the window's start) the owner-draw number at +60 and
//! the foreground colour (four f32) at +84. Rectangles are in MW2's virtual
//! 640 x 480 screen (854 wide at 16:9); alignments 8 / 9 / 10 are the
//! left or top edge, the centre, and the right or bottom edge of the
//! screen, 4 the whole screen, 2 its centre.
//!
//! The windows are found by that shape (the two rectangles of one size, sane
//! alignments and colour); the text that follows a window in the zone (its
//! name, its picture's name, its text) tells which one it is.

/// One menu or item window.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Where the window starts in the bytes given.
    pub at: usize,
    /// x, y, w, h in virtual units.
    pub rect: [f32; 4],
    pub horizontal: u8,
    pub vertical: u8,
    pub owner_draw: i32,
    /// r, g, b, a (0..=1).
    pub color: [f32; 4],
    /// The readable strings between this window and the next: its name,
    /// its material, its text, as the zone has them.
    pub strings: Vec<String>,
}

const RECT: usize = 20;
/// The window's fields the scan reads, from its start.
const NEED: usize = 100;

fn f32_at(b: &[u8], k: usize) -> f32 {
    f32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]])
}

fn window_at(b: &[u8], at: usize) -> Option<Window> {
    let w = b.get(at..at + NEED)?;
    let (r, c) = (&w[4..4 + RECT], &w[4 + RECT..4 + 2 * RECT]);
    // Real alignments, the second rectangle's the same or none.
    if r[18] != 0 || r[19] != 0 || r[16] > 10 || r[17] > 10 {
        return None;
    }
    if c[16..20] != r[16..20] && c[16..20] != [0; 4] {
        return None;
    }
    let rect = [f32_at(r, 0), f32_at(r, 4), f32_at(r, 8), f32_at(r, 12)];
    let client = [f32_at(c, 0), f32_at(c, 4), f32_at(c, 8), f32_at(c, 12)];
    // Real coordinates: zero, or of a size a menu would use (never the
    // tiny values that stray bytes read as).
    let sane = |v: &f32| *v == 0. || (v.is_finite() && (0.01..4000.).contains(&v.abs()));
    if !rect.iter().all(sane) || !client.iter().all(sane) {
        return None;
    }
    // The menu's offset moves an item, never resizes it.
    if rect[2] != client[2] || rect[3] != client[3] {
        return None;
    }
    let color = [f32_at(w, 84), f32_at(w, 88), f32_at(w, 92), f32_at(w, 96)];
    if !color.iter().all(|v| *v == 0. || (0.001..=1.0).contains(v)) || color[3] < 0.01 {
        return None;
    }
    // Something of it must say "a placed window": a size, a place or an edge.
    if rect == [0.; 4] && r[16] == 0 && r[17] == 0 {
        return None;
    }
    Some(Window {
        at,
        rect,
        horizontal: r[16],
        vertical: r[17],
        owner_draw: i32::from_le_bytes([w[60], w[61], w[62], w[63]]),
        color,
        strings: Vec::new(),
    })
}

/// The windows in these zone bytes, in order, each with the strings that
/// follow it.
pub fn windows(bytes: &[u8]) -> Vec<Window> {
    let mut out: Vec<Window> = Vec::new();
    let mut at = 0;
    while at + NEED <= bytes.len() {
        match window_at(bytes, at) {
            Some(w) => {
                out.push(w);
                at += 4 + 2 * RECT;
            }
            None => at += 1,
        }
    }
    for i in 0..out.len() {
        let end = out.get(i + 1).map_or(bytes.len(), |w| w.at);
        out[i].strings = strings(&bytes[out[i].at..end]);
    }
    out
}

/// Runs of four or more printable characters that hold a letter run (names
/// and texts, not floats that happen to read as text).
fn strings(b: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &c) in b.iter().chain(std::iter::once(&0)).enumerate() {
        let printable = (0x20..0x7f).contains(&c);
        match (start, printable) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                let run = &b[s..i];
                let letters = run
                    .windows(4)
                    .any(|w| w.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_'));
                if run.len() >= 4 && letters {
                    out.push(String::from_utf8_lossy(run).into_owned());
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up window as a zone has it.
    fn window(
        rect: [f32; 4],
        align: (u8, u8),
        owner_draw: i32,
        color: [f32; 4],
        offset_y: f32,
    ) -> Vec<u8> {
        let mut w = vec![0u8; 484];
        w[..4].copy_from_slice(&(-1i32).to_le_bytes());
        for (k, v) in rect.iter().enumerate() {
            w[4 + k * 4..8 + k * 4].copy_from_slice(&v.to_le_bytes());
        }
        w[20] = align.0;
        w[21] = align.1;
        let client = [rect[0], rect[1] - offset_y, rect[2], rect[3]];
        for (k, v) in client.iter().enumerate() {
            w[24 + k * 4..28 + k * 4].copy_from_slice(&v.to_le_bytes());
        }
        w[40] = align.0;
        w[41] = align.1;
        w[60..64].copy_from_slice(&owner_draw.to_le_bytes());
        for (k, v) in color.iter().enumerate() {
            w[84 + k * 4..88 + k * 4].copy_from_slice(&v.to_le_bytes());
        }
        w
    }

    #[test]
    fn finds_windows_and_their_strings() {
        let mut z = vec![0u8; 37];
        z.extend(window(
            [-349.5, -76., 349.5, 56.],
            (10, 10),
            0,
            [1., 1., 1., 0.65],
            -20.,
        ));
        z.extend([0xff; 8]);
        z.extend(b"hud_testbar\0DXT5\0");
        z.extend(window(
            [-130., -42.5, 0., 0.],
            (10, 10),
            117,
            [1., 1., 1., 0.65],
            -20.,
        ));
        z.extend(b"clipTest\0");
        z.extend([0u8; 64]);
        let w = windows(&z);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].at, 37);
        assert_eq!(w[0].rect, [-349.5, -76., 349.5, 56.]);
        assert_eq!((w[0].horizontal, w[0].vertical), (10, 10));
        assert_eq!(w[0].strings, ["hud_testbar", "DXT5"]);
        assert_eq!(w[1].owner_draw, 117);
        assert_eq!(w[1].color, [1., 1., 1., 0.65]);
        assert_eq!(w[1].strings, ["clipTest"]);
    }

    #[test]
    fn zeros_are_not_windows() {
        assert!(windows(&[0u8; 2000]).is_empty());
    }
}
