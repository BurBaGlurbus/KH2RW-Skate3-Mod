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
//! +9), its name, then the bone names (u16 each) and each non-root bone's
//! distance back to its parent (a byte each).
//!
//! A surfaces asset is its record (the surface count 32 bytes before the
//! name), its name, an 88-byte record a surface, then each surface's data
//! in order: blend weights if any, the vertices (32 bytes each), the rigid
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
}

const MODEL: usize = 408;

/// The bones of the model of this name, from zone bytes that hold it.
pub fn bones(zone: &[u8], model: &str, strings: &[Option<String>]) -> Result<Vec<Bone>, Error> {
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
        let names = at + key.len();
        let parents = names + count * 2;
        if parents + count - roots > zone.len() {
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
            out.push(Bone { name, parent });
        }
        return Ok(out);
    }
    format(format!("no model {model} in the zone"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    /// Inches: x forward, y left, z up.
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// The bone that carries it (a rigid vertex), None for a blended one.
    pub bone: Option<u16>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub vertices: Vec<Vertex>,
    /// Three a triangle; None when the surface shares its triangles with
    /// an asset loaded earlier (they are not in this one's data).
    pub indices: Option<Vec<u16>>,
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
        if let Some(s) = read_surfaces(zone, at + key.len(), count) {
            return Ok(s);
        }
    }
    format(format!("no surfaces {name} in the zone"))
}

fn read_surfaces(zone: &[u8], table: usize, count: usize) -> Option<Vec<Surface>> {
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
        if blend_ptr == -1 {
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
                    bone: None,
                });
            }
            at += vertex_count * VERTEX;
        }
        let mut bones = Vec::new();
        if lists_ptr == -1 {
            let lists = zone.get(at..at + list_count * 16)?.to_vec();
            at += list_count * 16;
            let mut next = 0usize;
            for l in lists.as_chunks::<16>().0 {
                let (bone, n) = (u16_at(l, 0) / 64, u16_at(l, 2) as usize);
                for v in vertices.iter_mut().skip(next).take(n) {
                    v.bone = Some(bone);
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
        out.push(Surface {
            vertices,
            indices,
            bones,
        });
    }
    Some(out)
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
        z.extend(record);
        z.extend(b"gun\0");
        for n in [1u16, 2, 3] {
            z.extend(n.to_le_bytes());
        }
        // a's parent is 1 back (root), b's 1 back (a).
        z.extend([1u8, 1]);
        z.extend([0u8; 64]);
        let b = bones(&z, "gun", &strings).unwrap();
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
        assert_eq!(s[0].vertices[2].bone, Some(5));
        assert_eq!(s[0].indices.as_deref(), Some(&[0u16, 1, 2][..]));
        assert_eq!(s[0].bones, [5]);
        assert_eq!(s[1].indices, None);
        assert_eq!(s[1].vertices[1].bone, Some(2));
    }
}
