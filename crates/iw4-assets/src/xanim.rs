//! IW4 animations (`xanim`) as the 64-bit PC build's zones hold them.
//!
//! An animation is a 136-byte record, its name, then: its bones' names
//! (u16 script strings), its notes (a u16 name and an f32 time 0..1, 8
//! bytes each), and six streams: bytes, shorts, ints, random shorts, random
//! bytes and random ints, with the counts the record gives. In the record:
//! the counts of bytes, shorts, ints, random bytes, random ints and the
//! last frame's number (u16 each from +8), a flags byte (bit 0: it loops),
//! ten bone counts (bytes from +21), the note count (+31), the random
//! short count and the index count (u32 at +36 and +40) and the frame
//! rate (f32 at +44).
//!
//! The bones are named in the order of how they turn: the first count
//! does not turn, then come bones turning about one axis with keys, about
//! any axis with keys, about one axis without keys, about any axis without
//! keys. A keyed bone takes its key count less one from the shorts, its
//! keys' frames from the bytes, and each key's quaternion (two or four
//! i16 over 32767; two are z and w) from the random shorts; an unkeyed one
//! takes its quaternion from the shorts.
//!
//! Places come after, each bone named by its number (a byte): first those
//! with keys of bytes, then with keys of shorts (the key count less one
//! from the shorts, a least value and a step as six f32 from the ints, the
//! frames from the bytes, each key three bytes or u16s scaled by the
//! step), then those with one place (three f32 from the ints), then those
//! with none (they keep the model's own).
//!
//! Only animations short enough to keep their frames as bytes with no
//! index stream are read (all of a weapon's are); others are refused.

use crate::{Error, format};

/// One bone's keys: (frame, value). No keys of a rotation never happens
/// (a bone that does not turn has the identity at frame 0); no keys of a
/// place means the model's own place.
#[derive(Clone, Debug, PartialEq)]
pub struct BoneTrack {
    pub name: String,
    pub rotation: Vec<(u16, [f32; 4])>,
    pub translation: Vec<(u16, [f32; 3])>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Anim {
    /// The last frame's number (the animation is this many frames long).
    pub frames: u16,
    pub framerate: f32,
    pub looping: bool,
    pub bones: Vec<BoneTrack>,
    /// Named moments, each at a part 0..1 of the animation.
    pub notes: Vec<(String, f32)>,
}

const RECORD: usize = 136;

struct Streams<'a> {
    bytes: &'a [u8],
    shorts: &'a [u8],
    ints: &'a [u8],
    random_shorts: &'a [u8],
    random_bytes: &'a [u8],
}

impl Streams<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (v, rest) = self.bytes.split_first()?;
        self.bytes = rest;
        Some(*v)
    }
    fn short(&mut self) -> Option<i16> {
        let (v, rest) = self.shorts.split_first_chunk::<2>()?;
        self.shorts = rest;
        Some(i16::from_le_bytes(*v))
    }
    fn float(&mut self) -> Option<f32> {
        let (v, rest) = self.ints.split_first_chunk::<4>()?;
        self.ints = rest;
        Some(f32::from_le_bytes(*v))
    }
    fn random_short(&mut self) -> Option<i16> {
        let (v, rest) = self.random_shorts.split_first_chunk::<2>()?;
        self.random_shorts = rest;
        Some(i16::from_le_bytes(*v))
    }
    fn random_byte(&mut self) -> Option<u8> {
        let (v, rest) = self.random_bytes.split_first()?;
        self.random_bytes = rest;
        Some(*v)
    }
    fn used_up(&self) -> bool {
        self.bytes.is_empty()
            && self.shorts.is_empty()
            && self.ints.is_empty()
            && self.random_shorts.is_empty()
            && self.random_bytes.is_empty()
    }
}

/// The animation of this name, from zone bytes that hold it.
pub fn find(zone: &[u8], name: &str, strings: &[Option<String>]) -> Result<Anim, Error> {
    let mut key = name.as_bytes().to_vec();
    key.push(0);
    let mut from = 0;
    while let Some(p) = zone[from..].windows(key.len()).position(|w| w == key) {
        let at = from + p;
        from = at + 1;
        if at < RECORD || zone[at - RECORD..at - RECORD + 8] != [0xff; 8] {
            continue;
        }
        if let Some(a) = read(zone, at - RECORD, at + key.len(), strings) {
            return Ok(a);
        }
    }
    format(format!(
        "no animation {name} in the zone (or one too long to read)"
    ))
}

fn read(zone: &[u8], record: usize, data: usize, strings: &[Option<String>]) -> Option<Anim> {
    let h = &zone[record..record + RECORD];
    let u16_at = |k: usize| u16::from_le_bytes([h[k], h[k + 1]]) as usize;
    let u32_at = |k: usize| u32::from_le_bytes([h[k], h[k + 1], h[k + 2], h[k + 3]]) as usize;
    let (bytes, shorts, ints, random_bytes, random_ints, frames) = (
        u16_at(8),
        u16_at(10),
        u16_at(12),
        u16_at(14),
        u16_at(16),
        u16_at(18),
    );
    let counts: [usize; 10] = std::array::from_fn(|k| h[21 + k] as usize);
    let notes = h[31] as usize;
    let (random_shorts, indices) = (u32_at(36), u32_at(40));
    let framerate = f32::from_le_bytes([h[44], h[45], h[46], h[47]]);
    let total = counts[9];
    // Frames past a byte or an index stream: not read.
    if frames >= 256 || indices != 0 || random_ints != 0 || total == 0 {
        return None;
    }
    if counts[..5].iter().sum::<usize>() != total || counts[5..9].iter().sum::<usize>() != total {
        return None;
    }
    if !(1.0..=240.).contains(&framerate) {
        return None;
    }
    let mut at = data;
    let mut take = |len: usize| {
        let s = zone.get(at..at + len)?;
        at += len;
        Some(s)
    };
    let text = |index: u16| {
        strings
            .get(index as usize)
            .cloned()
            .flatten()
            .unwrap_or_default()
    };
    let names: Vec<String> = take(total * 2)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| text(u16::from_le_bytes(*b)))
        .collect();
    let notes: Vec<(String, f32)> = take(notes * 8)?
        .as_chunks::<8>()
        .0
        .iter()
        .map(|n| {
            (
                text(u16::from_le_bytes([n[0], n[1]])),
                f32::from_le_bytes([n[4], n[5], n[6], n[7]]),
            )
        })
        .collect();
    let mut s = Streams {
        bytes: take(bytes)?,
        shorts: take(shorts * 2)?,
        ints: take(ints * 4)?,
        random_shorts: take(random_shorts * 2)?,
        random_bytes: take(random_bytes)?,
    };
    let mut bones: Vec<BoneTrack> = names
        .into_iter()
        .map(|name| BoneTrack {
            name,
            rotation: Vec::new(),
            translation: Vec::new(),
        })
        .collect();
    let unit = |v: i16| v as f32 / 32767.;
    let mut bone = 0;
    for b in bones.iter_mut().take(counts[0]) {
        b.rotation.push((0, [0., 0., 0., 1.]));
    }
    bone += counts[0];
    // Keyed rotations: about one axis (z and w), then about any.
    for (count, parts) in [(counts[1], 2), (counts[2], 4)] {
        for b in bones.iter_mut().skip(bone).take(count) {
            let keys = s.short()? as u16 as usize + 1;
            let frames: Vec<u16> = (0..keys)
                .map(|_| s.byte().map(u16::from))
                .collect::<Option<_>>()?;
            for f in frames {
                let q = if parts == 2 {
                    [0., 0., unit(s.random_short()?), unit(s.random_short()?)]
                } else {
                    [
                        unit(s.random_short()?),
                        unit(s.random_short()?),
                        unit(s.random_short()?),
                        unit(s.random_short()?),
                    ]
                };
                b.rotation.push((f, q));
            }
        }
        bone += count;
    }
    for b in bones.iter_mut().skip(bone).take(counts[3]) {
        b.rotation
            .push((0, [0., 0., unit(s.short()?), unit(s.short()?)]));
    }
    bone += counts[3];
    for b in bones.iter_mut().skip(bone).take(counts[4]) {
        b.rotation.push((
            0,
            [
                unit(s.short()?),
                unit(s.short()?),
                unit(s.short()?),
                unit(s.short()?),
            ],
        ));
    }
    // Places: keyed with bytes, keyed with shorts, one place, none.
    for (count, wide) in [(counts[5], false), (counts[6], true)] {
        for _ in 0..count {
            let b = s.byte()? as usize;
            let keys = s.short()? as u16 as usize + 1;
            let least = [s.float()?, s.float()?, s.float()?];
            let step = [s.float()?, s.float()?, s.float()?];
            let frames: Vec<u16> = (0..keys)
                .map(|_| s.byte().map(u16::from))
                .collect::<Option<_>>()?;
            let track = &mut bones.get_mut(b)?.translation;
            for f in frames {
                let mut v = [0f32; 3];
                for (k, c) in v.iter_mut().enumerate() {
                    let raw = if wide {
                        s.random_short()? as u16 as f32
                    } else {
                        s.random_byte()? as f32
                    };
                    *c = least[k] + step[k] * raw;
                }
                track.push((f, v));
            }
        }
    }
    for _ in 0..counts[7] {
        let b = s.byte()? as usize;
        let v = [s.float()?, s.float()?, s.float()?];
        bones.get_mut(b)?.translation.push((0, v));
    }
    for _ in 0..counts[8] {
        s.byte()?;
    }
    // A true animation uses its streams to the last byte.
    if !s.used_up() {
        return None;
    }
    Some(Anim {
        frames: frames as u16,
        framerate,
        looping: h[20] & 1 != 0,
        bones,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_keys_places_and_notes() {
        let strings: Vec<Option<String>> = [
            None,
            Some("still"),
            Some("turns"),
            Some("fixed"),
            Some("end"),
        ]
        .into_iter()
        .map(|s| s.map(str::to_owned))
        .collect();
        // Three bones: one that does not turn, one keyed about any axis
        // (two keys), one with one quaternion. Places: bone 1 keyed with
        // bytes (two keys), bone 2 one place, bone 0 none.
        let bytes: Vec<u8> = vec![0, 10, 1, 0, 10, 2, 0];
        let mut shorts: Vec<i16> = vec![1];
        shorts.extend([0, 0, 32767, 0]);
        shorts.push(1);
        let floats: Vec<f32> = vec![1., 2., 3., 0.5, 0.5, 0.5, 7., 8., 9.];
        let random_shorts: Vec<i16> = vec![0, 0, 0, 32767, 32767, 0, 0, 0];
        let random_bytes: Vec<u8> = vec![0, 0, 0, 2, 4, 6];
        let mut record = vec![0u8; RECORD];
        record[..8].copy_from_slice(&[0xff; 8]);
        let counts16 = [
            bytes.len(),
            shorts.len(),
            floats.len(),
            random_bytes.len(),
            0,
            10,
        ];
        for (k, c) in counts16.iter().enumerate() {
            record[8 + k * 2..10 + k * 2].copy_from_slice(&(*c as u16).to_le_bytes());
        }
        record[20] = 1;
        record[21..31].copy_from_slice(&[1, 0, 1, 0, 1, 1, 0, 1, 1, 3]);
        record[31] = 1;
        record[36..40].copy_from_slice(&(random_shorts.len() as u32).to_le_bytes());
        record[44..48].copy_from_slice(&30f32.to_le_bytes());
        let mut z = vec![9u8; 11];
        z.extend(record);
        z.extend(b"test_anim\0");
        for n in [1u16, 2, 3] {
            z.extend(n.to_le_bytes());
        }
        z.extend(4u16.to_le_bytes());
        z.extend([0, 0]);
        z.extend(1f32.to_le_bytes());
        z.extend(&bytes);
        for v in &shorts {
            z.extend(v.to_le_bytes());
        }
        for v in &floats {
            z.extend(v.to_le_bytes());
        }
        for v in &random_shorts {
            z.extend(v.to_le_bytes());
        }
        z.extend(&random_bytes);
        let a = find(&z, "test_anim", &strings).unwrap();
        assert_eq!((a.frames, a.framerate, a.looping), (10, 30., true));
        assert_eq!(a.notes, [("end".to_owned(), 1.)]);
        assert_eq!(a.bones[0].rotation, [(0, [0., 0., 0., 1.])]);
        assert!(a.bones[0].translation.is_empty());
        assert_eq!(
            a.bones[1].rotation,
            [(0, [0., 0., 0., 1.]), (10, [1., 0., 0., 0.])]
        );
        assert_eq!(
            a.bones[1].translation,
            [(0, [1., 2., 3.]), (10, [2., 4., 6.])]
        );
        assert_eq!(a.bones[2].rotation, [(0, [0., 0., 1., 0.])]);
        assert_eq!(a.bones[2].translation, [(0, [7., 8., 9.])]);
        // One byte short: refused.
        z.pop();
        assert!(find(&z, "test_anim", &strings).is_err());
    }
}
