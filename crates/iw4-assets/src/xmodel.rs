//! IW4 models as the 64-bit PC build's zones hold them: a model's bones
//! and the surfaces of its `xmodelsurfs` (named after the model with the
//! level of detail, as `viewmodel_m410`).
//!
//! The zone starts with its header (40 bytes), the script string count and
//! the asset count with their pointers (32 bytes), then one 8-byte pointer
//! a script string (-1: the string follows, in order) and the strings. A
//! model's bone names are indices into them.
//!
//! A model is a 408-byte record (the bone count at +8, root bone count at
//! +9, surface count at +10), its name, then the bone names (u16 each),
//! each non-root bone's distance back to its parent (a byte each), its
//! rotation from its parent (four i16, x y z w over 32767) and its place
//! from its parent (three f32), a class byte a bone, each bone's rest
//! transform in the model (a quaternion and a place as seven f32, and a
//! weight), and a pointer a surface to its material (-1: the material
//! follows, with its pictures' names).
//!
//! A surfaces asset is its record (the surface count 32 bytes before the
//! name), its name, an 88-byte record a surface, then each surface's data
//! in order: blend weights if any (u16s: a vertex of one bone has its bone,
//! one of two its bones and the second's weight over 65536, and so on to
//! four), the vertices (32 bytes each, the blended ones first), the rigid
//! vertex lists (16 bytes each, with their collision trees) and, when not
//! shared with an earlier asset, the triangles' indices (u16 each).
//!
//! A vertex is its place (three f32, inches: x forward, y left, z up), a
//! sign, a colour, the texture place (two IEEE half floats, u in the high
//! half) and the packed normal and tangent. A rigid list gives the bone
//! (its number times 64) of the next so many vertices.

use crate::{Error, format};

fn u16_at(b: &[u8], k: usize) -> u16 {
    u16::from_le_bytes([b[k], b[k + 1]])
}
fn u32_at(b: &[u8], k: usize) -> u32 {
    u32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]])
}
fn i64_at(b: &[u8], k: usize) -> i64 {
    i64::from_le_bytes([
        b[k],
        b[k + 1],
        b[k + 2],
        b[k + 3],
        b[k + 4],
        b[k + 5],
        b[k + 6],
        b[k + 7],
    ])
}
fn f32_at(b: &[u8], k: usize) -> f32 {
    f32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]])
}

/// The zone's script strings by index, from the zone's first bytes (None:
/// an empty slot, or the bytes given end before it).
pub fn script_strings(head: &[u8]) -> Vec<Option<String>> {
    const TABLE: usize = 72;
    if head.len() < TABLE {
        return Vec::new();
    }
    let count = u32_at(head, 40) as usize;
    let mut at = TABLE + count * 8;
    let mut out = Vec::with_capacity(count.min(1 << 16));
    for i in 0..count.min(1 << 16) {
        let slot = TABLE + i * 8;
        if slot + 8 > head.len() || i64_at(head, slot) != -1 {
            out.push(None);
            continue;
        }
        let Some(len) = head.get(at..).and_then(|b| b.iter().position(|&c| c == 0)) else {
            out.push(None);
            continue;
        };
        out.push(Some(
            String::from_utf8_lossy(&head[at..at + len]).into_owned(),
        ));
        at += len + 1;
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    /// Its rotation (x, y, z, w) and place from its parent at rest.
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
    /// Its rest rotation and place in the model.
    pub rest_rotation: [f32; 4],
    pub rest_translation: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub bones: Vec<Bone>,
    /// A surface's colour picture, when its material is written with the
    /// model (None: a material loaded earlier in the zone).
    pub pictures: Vec<Option<String>>,
}

const MODEL: usize = 408;

/// The model of this name, from zone bytes that hold it.
pub fn model(zone: &[u8], model: &str, strings: &[Option<String>]) -> Result<Model, Error> {
    let mut key = model.as_bytes().to_vec();
    key.push(0);
    let mut from = 0;
    while let Some(p) = zone[from..].windows(key.len()).position(|w| w == key) {
        let at = from + p;
        from = at + 1;
        // The record ends where the name starts, and starts with the
        // name's pointer written as "follows".
        if at < MODEL || i64_at(zone, at - MODEL) != -1 {
            continue;
        }
        let (count, roots) = (zone[at - MODEL + 8] as usize, zone[at - MODEL + 9] as usize);
        if count == 0 || roots == 0 || roots > count {
            continue;
        }
        let surfaces = zone[at - MODEL + 10] as usize;
        let child = count - roots;
        let names = at + key.len();
        let parents = names + count * 2;
        let quats = parents + child;
        let places = quats + child * 8;
        let rests = places + child * 12 + count;
        let materials = rests + count * 32;
        if materials + surfaces * 8 > zone.len() {
            continue;
        }
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let name = strings
                .get(u16_at(zone, names + i * 2) as usize)
                .cloned()
                .flatten()
                .unwrap_or_default();
            let parent = (i >= roots)
                .then(|| i.checked_sub(zone[parents + i - roots] as usize))
                .flatten();
            let (rotation, translation) = match i.checked_sub(roots) {
                Some(k) => {
                    let q = quats + k * 8;
                    let t = places + k * 12;
                    (
                        std::array::from_fn(|c| u16_at(zone, q + c * 2) as i16 as f32 / 32767.),
                        std::array::from_fn(|c| f32_at(zone, t + c * 4)),
                    )
                }
                None => ([0., 0., 0., 1.], [0.; 3]),
            };
            let r = rests + i * 32;
            out.push(Bone {
                name,
                parent,
                rotation,
                translation,
                rest_rotation: std::array::from_fn(|c| f32_at(zone, r + c * 4)),
                rest_translation: std::array::from_fn(|c| f32_at(zone, r + 16 + c * 4)),
            });
        }
        // The materials written with the model follow in surface order,
        // each named `mc/...` with its pictures' names after it: the colour
        // picture is the one ending `_col`.
        let inline: Vec<bool> = (0..surfaces)
            .map(|k| i64_at(zone, materials + k * 8) == -1)
            .collect();
        let mut pictures = vec![None; surfaces];
        let scan = materials + surfaces * 8;
        let texts = printable(&zone[scan..(scan + 0x4000).min(zone.len())]);
        let mut starts: Vec<usize> = texts
            .iter()
            .enumerate()
            .filter(|(_, (_, t))| t.starts_with("mc/"))
            .map(|(k, _)| k)
            .collect();
        starts.push(texts.len());
        let mut next = 0;
        for (k, written) in inline.iter().enumerate() {
            if !written || next + 1 >= starts.len() {
                continue;
            }
            pictures[k] = texts[starts[next]..starts[next + 1]]
                .iter()
                .map(|(_, t)| t)
                .find(|t| t.ends_with("_col"))
                .cloned();
            next += 1;
        }
        return Ok(Model {
            bones: out,
            pictures,
        });
    }
    format(format!("no model {model} in the zone"))
}

/// Runs of five or more printable characters, with where each starts.
fn printable(b: &[u8]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &c) in b.iter().chain(std::iter::once(&0)).enumerate() {
        match (start, (0x20..0x7f).contains(&c)) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                if i - s >= 5 {
                    out.push((s, String::from_utf8_lossy(&b[s..i]).into_owned()));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    /// Inches: x forward, y left, z up, in the model at rest.
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// The bones that carry it and how much each does (unused ones 0).
    pub bones: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub vertices: Vec<Vertex>,
    /// Three a triangle; None when the surface shares its triangles with
    /// an asset loaded earlier (they are not in this one's data).
    pub indices: Option<Vec<u16>>,
    /// Where shared triangles are: their place among all the zone's
    /// triangle data (see [`surfaces_with_shared`]).
    pub shared: Option<u64>,
    /// The bones its vertices hang on.
    pub bones: Vec<u16>,
}

const SURFS_HEAD: usize = 48;
const SURFACE: usize = 88;
const VERTEX: usize = 32;

fn half(h: u16) -> f32 {
    let (sign, exp, frac) = (h >> 15, (h >> 10) & 0x1f, (h & 0x3ff) as f32);
    let v = match exp {
        0 => frac / 1024. * 2f32.powi(-14),
        31 => f32::INFINITY,
        e => (1. + frac / 1024.) * 2f32.powi(e as i32 - 15),
    };
    if sign == 1 { -v } else { v }
}

/// The surfaces of the surfaces asset of this name (a model's name and its
/// level of detail, as `viewmodel_m410`), from zone bytes that hold it.
pub fn surfaces(zone: &[u8], name: &str) -> Result<Vec<Surface>, Error> {
    let mut key = name.as_bytes().to_vec();
    key.push(0);
    let mut from = 0;
    while let Some(p) = zone[from..].windows(key.len()).position(|w| w == key) {
        let at = from + p;
        from = at + 1;
        if at < SURFS_HEAD
            || i64_at(zone, at - SURFS_HEAD) != -1
            || i64_at(zone, at - SURFS_HEAD + 8) != -1
        {
            continue;
        }
        let count = u16_at(zone, at - SURFS_HEAD + 16) as usize;
        if count == 0 || count > 256 {
            continue;
        }
        if let Some((s, _)) = read_surfaces(zone, at + key.len(), count) {
            return Ok(s);
        }
    }
    format(format!("no surfaces {name} in the zone"))
}

/// As [`surfaces`], with the triangles a surface shares with an earlier
/// asset filled in. The zone keeps all its surfaces' triangle data in one
/// run, each surface's own triangles starting on a 16-byte step, and a
/// shared surface names its triangles by their place in that run: so every
/// surfaces asset from the zone's start to this one is walked, in order.
/// `zone` must hold the zone from its first byte.
pub fn surfaces_with_shared(zone: &[u8], name: &str) -> Result<Vec<Surface>, Error> {
    let mut key = name.as_bytes().to_vec();
    key.push(0);
    // Each own triangle list: its place in the run, where its bytes are.
    let mut run: Vec<(u64, usize, usize)> = Vec::new();
    let mut place = 0u64;
    let mut at = 0usize;
    while at + SURFS_HEAD + 8 < zone.len() {
        // A surfaces record: two "follows" pointers, the count, then (48
        // bytes from its start) a name of lower-case letters, digits, _.
        if zone[at..at + 16] != [0xff; 16] {
            at += 1;
            continue;
        }
        let count = u16_at(zone, at + 16) as usize;
        let name_at = at + SURFS_HEAD;
        let len = zone[name_at..(name_at + 96).min(zone.len())]
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(0);
        let named = len >= 4
            && zone[name_at..name_at + len]
                .iter()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_');
        if !(1..=128).contains(&count) || !named || zone[at + 18..at + 20] != [0, 0] {
            at += 1;
            continue;
        }
        let table = name_at + len + 1;
        let Some((mut found, end)) = read_surfaces(zone, table, count) else {
            at += 1;
            continue;
        };
        // Its own triangle lists take their places in the run.
        for (k, s) in found.iter().enumerate() {
            if let (Some(idx), Some(from)) = (&s.indices, own_indices_at(zone, table, count, k)) {
                place = place.div_ceil(16) * 16;
                run.push((place, from, idx.len()));
                place += idx.len() as u64 * 2;
            }
        }
        if zone[name_at..name_at + len + 1] == key[..] {
            for s in &mut found {
                if let (None, Some(want)) = (&s.indices, s.shared)
                    && let Some(&(_, from, n)) = run.iter().find(|(p, _, _)| *p == want)
                {
                    let idx: Vec<u16> = zone[from..from + n * 2]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| u16::from_le_bytes(*b))
                        .collect();
                    if idx.iter().all(|&i| (i as usize) < s.vertices.len()) {
                        s.indices = Some(idx);
                    }
                }
            }
            return Ok(found);
        }
        at = end;
    }
    format(format!("no surfaces {name} in the zone"))
}

/// Where surface `k`'s own triangle data is in the zone (walking the
/// asset's data as `read_surfaces` does).
fn own_indices_at(zone: &[u8], table: usize, count: usize, k: usize) -> Option<usize> {
    read_surfaces_to(zone, table, count, Some(k)).map(|(_, at)| at)
}

fn read_surfaces(zone: &[u8], table: usize, count: usize) -> Option<(Vec<Surface>, usize)> {
    read_surfaces_to(zone, table, count, None)
}

/// Reads the surfaces; with `stop`, ends where that surface's own triangle
/// data starts and gives that place.
fn read_surfaces_to(
    zone: &[u8],
    table: usize,
    count: usize,
    stop: Option<usize>,
) -> Option<(Vec<Surface>, usize)> {
    let mut at = table + count * SURFACE;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let s = zone.get(table + i * SURFACE..table + (i + 1) * SURFACE)?;
        let (vertex_count, triangle_count) = (u16_at(s, 2) as usize, u16_at(s, 4) as usize);
        let blend: usize = (0..4)
            .map(|k| u16_at(s, 24 + k * 2) as usize * (1 + 2 * k))
            .sum();
        let (indices_ptr, blend_ptr, vertices_ptr, lists_ptr) =
            (i64_at(s, 16), i64_at(s, 32), i64_at(s, 40), i64_at(s, 56));
        let list_count = u32_at(s, 48) as usize;
        // A vertex of k + 1 bones is 1 + 2k u16s.
        let mut blended: Vec<([u16; 4], [f32; 4])> = Vec::new();
        if blend_ptr == -1 {
            let data = zone.get(at..at + blend * 2)?;
            let mut w = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b));
            for k in 0..4usize {
                for _ in 0..u16_at(s, 24 + k * 2) {
                    let mut bones = [w.next()? / 64, 0, 0, 0];
                    let mut weights = [1f32, 0., 0., 0.];
                    for extra in 1..=k {
                        bones[extra] = w.next()? / 64;
                        weights[extra] = w.next()? as f32 / 65536.;
                        weights[0] -= weights[extra];
                    }
                    blended.push((bones, weights));
                }
            }
            at += blend * 2;
        }
        let mut vertices = Vec::with_capacity(vertex_count);
        if vertices_ptr == -1 {
            let data = zone.get(at..at + vertex_count * VERTEX)?;
            for v in data.as_chunks::<VERTEX>().0 {
                let position = [f32_at(v, 0), f32_at(v, 4), f32_at(v, 8)];
                if !position.iter().all(|c| c.is_finite() && c.abs() < 1.0e5) {
                    return None;
                }
                let packed = u32_at(v, 20);
                // The packed normal: three signed bytes scaled by the fourth.
                let scale = (v[27] as f32 + 192.) / 32385.;
                let normal = [
                    (v[24] as f32 - 127.) * scale,
                    (v[25] as f32 - 127.) * scale,
                    (v[26] as f32 - 127.) * scale,
                ];
                vertices.push(Vertex {
                    position,
                    normal,
                    uv: [half((packed >> 16) as u16), half(packed as u16)],
                    bones: [0; 4],
                    weights: [0.; 4],
                });
            }
            at += vertex_count * VERTEX;
        }
        let mut bones = Vec::new();
        for (v, (b, w)) in vertices.iter_mut().zip(&blended) {
            v.bones = *b;
            v.weights = *w;
            for (bone, weight) in b.iter().zip(w) {
                if *weight > 0. && !bones.contains(bone) {
                    bones.push(*bone);
                }
            }
        }
        if lists_ptr == -1 {
            let lists = zone.get(at..at + list_count * 16)?.to_vec();
            at += list_count * 16;
            let mut next = blended.len();
            for l in lists.as_chunks::<16>().0 {
                let (bone, n) = (u16_at(l, 0) / 64, u16_at(l, 2) as usize);
                for v in vertices.iter_mut().skip(next).take(n) {
                    v.bones = [bone, 0, 0, 0];
                    v.weights = [1., 0., 0., 0.];
                }
                next += n;
                if !bones.contains(&bone) {
                    bones.push(bone);
                }
                // Its collision tree: a 56-byte record, 16-byte nodes, u16
                // leaves.
                if i64_at(l, 8) == -1 {
                    let t = zone.get(at..at + 56)?;
                    let (nodes, leaves) = (u32_at(t, 24) as usize, u32_at(t, 40) as usize);
                    let (nodes_ptr, leaves_ptr) = (i64_at(t, 32), i64_at(t, 48));
                    at += 56;
                    if nodes_ptr == -1 {
                        at += nodes * 16;
                    }
                    if leaves_ptr == -1 {
                        at += leaves * 2;
                    }
                }
            }
        }
        if stop == Some(i) {
            return Some((out, at));
        }
        let indices = if indices_ptr == -1 {
            let data = zone.get(at..at + triangle_count * 6)?;
            at += triangle_count * 6;
            let idx: Vec<u16> = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .collect();
            if idx.iter().any(|&i| i as usize >= vertex_count) {
                return None;
            }
            Some(idx)
        } else {
            None
        };
        // A shared pointer is its block (7) and its place plus one.
        let shared = (indices_ptr > 0).then(|| (indices_ptr as u64 & 0x0fff_ffff) - 1);
        out.push(Surface {
            vertices,
            indices,
            shared,
            bones,
        });
    }
    Some((out, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_strings_in_order() {
        let mut z = vec![0u8; 72];
        z[40..44].copy_from_slice(&3u32.to_le_bytes());
        z.extend(0i64.to_le_bytes());
        z.extend((-1i64).to_le_bytes());
        z.extend((-1i64).to_le_bytes());
        z.extend(b"j_gun\0tag_clip\0");
        assert_eq!(
            script_strings(&z),
            [None, Some("j_gun".to_owned()), Some("tag_clip".to_owned())]
        );
    }

    #[test]
    fn model_bones() {
        let strings = vec![
            None,
            Some("root".to_owned()),
            Some("a".to_owned()),
            Some("b".to_owned()),
        ];
        let mut z = vec![7u8; 30];
        let mut record = vec![0u8; MODEL];
        record[..8].copy_from_slice(&(-1i64).to_le_bytes());
        record[8] = 3;
        record[9] = 1;
        record[10] = 1;
        z.extend(record);
        z.extend(b"gun\0");
        for n in [1u16, 2, 3] {
            z.extend(n.to_le_bytes());
        }
        // a's parent is 1 back (root), b's 1 back (a).
        z.extend([1u8, 1]);
        // Rotations and places from the parent, class bytes, rest transforms
        // (the root's and a's plain, b's moved), one material loaded earlier.
        for q in [[0i16, 0, 0, 32767], [0, 0, 32767, 0]] {
            for c in q {
                z.extend(c.to_le_bytes());
            }
        }
        for t in [[1f32, 2., 3.], [4., 5., 6.]] {
            for c in t {
                z.extend(c.to_le_bytes());
            }
        }
        z.extend([0u8; 3]);
        for rest in [
            [0f32, 0., 0., 1., 0., 0., 0., 2.],
            [0., 0., 0., 1., 1., 2., 3., 2.],
            [0., 0., 1., 0., 5., 7., 9., 2.],
        ] {
            for c in rest {
                z.extend(c.to_le_bytes());
            }
        }
        z.extend((-1i64).to_le_bytes());
        z.extend([0xffu8; 24]);
        z.extend(b"mc/mtl_gun\0\0\0gun_nml\0gun_col\0");
        let m = model(&z, "gun", &strings).unwrap();
        let b = &m.bones;
        assert_eq!(m.pictures, [Some("gun_col".to_owned())]);
        assert_eq!(b[2].rotation, [0., 0., 1., 0.]);
        assert_eq!(b[1].translation, [1., 2., 3.]);
        assert_eq!(b[2].rest_translation, [5., 7., 9.]);
        assert_eq!(b.len(), 3);
        assert_eq!((b[0].name.as_str(), b[0].parent), ("root", None));
        assert_eq!((b[1].name.as_str(), b[1].parent), ("a", Some(0)));
        assert_eq!((b[2].name.as_str(), b[2].parent), ("b", Some(1)));
    }

    fn vertex(p: [f32; 3], u: u16, v: u16) -> Vec<u8> {
        let mut b = Vec::new();
        for c in p {
            b.extend(c.to_le_bytes());
        }
        b.extend(1f32.to_le_bytes());
        b.extend([0xff; 4]);
        b.extend(((u as u32) << 16 | v as u32).to_le_bytes());
        // Normal straight up: z byte 254 at full scale.
        b.extend([127, 127, 254, 63]);
        b.extend([127, 254, 127, 63]);
        b
    }

    #[test]
    fn surfaces_with_and_without_their_own_triangles() {
        let mut z = vec![3u8; 20];
        let mut head = vec![0u8; SURFS_HEAD];
        head[..16].copy_from_slice(&[0xff; 16]);
        head[16..18].copy_from_slice(&2u16.to_le_bytes());
        z.extend(head);
        z.extend(b"gun10\0");
        let record = |vertices: u16, triangles: u16, own: bool| {
            let mut s = vec![0u8; SURFACE];
            s[2..4].copy_from_slice(&vertices.to_le_bytes());
            s[4..6].copy_from_slice(&triangles.to_le_bytes());
            let indices: i64 = if own { -1 } else { 0x7000_0001 };
            s[16..24].copy_from_slice(&indices.to_le_bytes());
            s[40..48].copy_from_slice(&(-1i64).to_le_bytes());
            s[48..52].copy_from_slice(&1u32.to_le_bytes());
            s[56..64].copy_from_slice(&(-1i64).to_le_bytes());
            s
        };
        z.extend(record(3, 1, true));
        z.extend(record(3, 1, false));
        for bone in [5u16, 2] {
            // 0x3c00 is 1.0 and 0x3800 0.5 as half floats.
            z.extend(vertex([1., 2., 3.], 0x3c00, 0x3800));
            z.extend(vertex([4., 5., 6.], 0, 0));
            z.extend(vertex([7., 8., 9.], 0, 0));
            let mut list = vec![0u8; 16];
            list[..2].copy_from_slice(&(bone * 64).to_le_bytes());
            list[2..4].copy_from_slice(&3u16.to_le_bytes());
            z.extend(list);
            if bone == 5 {
                for i in [0u16, 1, 2] {
                    z.extend(i.to_le_bytes());
                }
            }
        }
        let s = surfaces(&z, "gun10").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].vertices[0].position, [1., 2., 3.]);
        assert_eq!(s[0].vertices[0].uv, [1., 0.5]);
        assert!((s[0].vertices[0].normal[2] - 1.).abs() < 0.01);
        assert_eq!(s[0].vertices[2].bones[0], 5);
        assert_eq!(s[0].vertices[2].weights, [1., 0., 0., 0.]);
        assert_eq!(s[0].indices.as_deref(), Some(&[0u16, 1, 2][..]));
        assert_eq!(s[0].bones, [5]);
        assert_eq!(s[1].indices, None);
        assert_eq!(s[1].shared, Some(0));
        // The second surface's triangles are the first's (place 0 of the
        // zone's triangle data): found when the zone is walked.
        let s = surfaces_with_shared(&z, "gun10").unwrap();
        assert_eq!(s[1].indices.as_deref(), Some(&[0u16, 1, 2][..]));
        assert_eq!(s[1].vertices[1].bones[0], 2);
    }
}
