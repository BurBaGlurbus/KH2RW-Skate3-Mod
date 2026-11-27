//! Skate 3's trick and score display: its trickdisplay movie (run by
//! skate-sim's `ScoreHud`) drawn on the HUD canvas.
//!
//! The movie draws textured triangles in 1280 x 720 with the colour
//! `clamp(texel * multiply + add)`. The canvas multiplies by the vertex
//! colour and blends by alpha, or adds `colour * alpha`; so each draw is the
//! texture times `multiply`, then (when the draw has an add) a white copy of
//! the texture with the same alpha, coloured `add`, added on top. That is the
//! movie's colour exactly while `add` has no alpha or negative part, which
//! holds for every draw of the display (checked over a ride of tricks).

use kh2mod::{Color, hud, log};
use skate_sim::host_hud::{Draw, ScoreHud};
use std::collections::HashMap;
use std::path::Path;

/// One of the display's pictures, and its white copy for the add term.
struct Picture {
    texture: hud::Texture,
    white: hud::Texture,
}

/// The display's pictures on the canvas (uploaded once for the game).
pub struct Pictures(HashMap<String, Picture>);

impl Pictures {
    /// Uploads every picture `display` draws with, read from `root` (the
    /// prepared `private/hud`).
    pub fn upload(root: &Path, display: &ScoreHud) -> Result<Pictures, String> {
        let mut pictures = HashMap::new();
        for (name, [width, height]) in display.texture_files() {
            let path = root.join(&name);
            let rgba = skate_vfs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if rgba.len() != width as usize * height as usize * 4 {
                return Err(format!("{name} is not {width} x {height}"));
            }
            let white: Vec<u8> = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [255, 255, 255, p[3]])
                .collect();
            let texture = hud::Texture::new(width, height, &rgba);
            let white_texture = hud::Texture::new(width, height, &white);
            let (Some(texture), Some(white)) = (texture, white_texture) else {
                return Err(format!("the canvas took no more pictures at {name}"));
            };
            pictures.insert(name, Picture { texture, white });
        }
        Ok(Pictures(pictures))
    }
}

fn byte(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}

fn vertices(draw: &Draw, color: Color) -> Vec<hud::Vertex> {
    draw.vertices
        .iter()
        .map(|v| hud::Vertex {
            x: v.position[0],
            y: v.position[1],
            u: v.uv[0],
            v: v.uv[1],
            color,
        })
        .collect()
}

/// Draws this tick's display.
pub fn draw(draws: &[Draw], pictures: &Pictures) {
    for d in draws {
        // A unit with no texture is its colour alone (the canvas's white).
        let (texture, white) = if d.texture.is_empty() {
            (None, None)
        } else {
            match pictures.0.get(&d.texture) {
                Some(p) => (Some(p.texture), Some(p.white)),
                None => continue,
            }
        };
        let [r, g, b, a] = d.multiply.map(byte);
        hud::triangles(texture, &vertices(d, Color(r, g, b, a)), false);
        if d.add[..3].iter().any(|&x| x > 0.) {
            let [r, g, b, _] = d.add.map(byte);
            hud::triangles(white, &vertices(d, Color(r, g, b, a)), true);
        }
    }
}

/// The display for a ride, its pictures uploaded the first time; None (and
/// a line in the log) if it cannot be shown.
pub fn start(
    root: &Path,
    sim: &skate_sim::Sim,
    pictures: &mut Option<Pictures>,
) -> Option<ScoreHud> {
    let display = match ScoreHud::load(root, sim) {
        Ok(d) => d,
        Err(e) => {
            log::warn(&format!("Skate 3's trick display could not load: {e}"));
            return None;
        }
    };
    if pictures.is_none() {
        match Pictures::upload(root, &display) {
            Ok(p) => *pictures = Some(p),
            Err(e) => {
                log::warn(&format!("Skate 3's trick display could not load: {e}"));
                return None;
            }
        }
    }
    Some(display)
}

/// One step of the display after the sim's, then its drawing.
pub fn step(display: &mut ScoreHud, sim: &skate_sim::Sim, pictures: &Pictures) {
    if let Err(e) = display.update(sim) {
        log::warn(&format!("Skate 3's trick display stopped: {e}"));
    }
    match display.draws() {
        Ok(draws) => draw(&draws, pictures),
        Err(e) => log::warn(&format!("Skate 3's trick display stopped: {e}")),
    }
}
