//! MW2 mode's view model: MW2's own hands and M4A1 from the player's
//! install, moved by MW2's own animations.
//!
//! From `common_mp.ff`: the hands (`viewmodel_base_viewhands`, surfaces
//! `viewhands_us_army40`), the rifle (`viewmodel_m4`, surfaces
//! `viewmodel_m410`) hung on the hands' `tag_weapon`, and the rifle's
//! animations (`viewmodel_m4_idle`, `_fire`, `_reload`, ...). They are kept
//! in the cache as one file (`mw2/view/rig.bin`); the colour pictures come
//! with the HUD's.
//!
//! Each tick the playing animation gives every bone its turn and place from
//! its parent (a bone the animation leaves alone keeps the model's own
//! place), the aim animation moves `tag_ads` (the hands and rifle hang from
//! it, the camera does not), and the meshes are skinned here and handed to
//! the game (`mesh_update`): the game draws a mod's mesh as it is given.
//! The camera is the model's origin, looking along x (MW2: x forward, y
//! left, z up, inches).

use bevy::math::{Mat4, Quat, Vec3};
use iw4_assets::{xanim, xmodel};
use kh2mod::{Color, cache, log, mesh};
use std::collections::HashMap;

pub const RIG: &str = "mw2/view/rig.bin";
/// How much of the zone holds the hands, the rifle and its animations.
pub const ZONE_HEAD: usize = 0x300_0000;
const HANDS: (&str, &str) = ("viewmodel_base_viewhands", "viewhands_us_army40");
const GUN: (&str, &str) = ("viewmodel_m4", "viewmodel_m410");
/// The hands' bone the rifle's root hangs on.
const GUN_PARENT: &str = "tag_weapon";
/// The bones of the bare rifle (the model carries every attachment too,
/// each on a bone of its own).
const GUN_BONES: [&str; 4] = ["j_gun", "j_reload", "tag_clip", "tag_sight_on"];
const GUN_PICTURE: &str = "weapon_m4_short_col";
/// The hands' surfaces whose material is not written with the model wear
/// the sleeve's picture.
const HANDS_PICTURE: &str = "us_army_sleeve_gps_col";
/// The pictures the meshes wear (read with the HUD's pictures).
pub const PICTURES: [&str; 4] = [
    GUN_PICTURE,
    "us_army_glove_col",
    HANDS_PICTURE,
    "us_army_alpha_col",
];
/// The rifle's animations, by what MW2 mode calls them.
const ANIMS: [(&str, &str); 12] = [
    ("idle", "viewmodel_m4_idle"),
    ("fire", "viewmodel_m4_fire"),
    ("ads_fire", "viewmodel_m4_ads_fire"),
    ("reload", "viewmodel_m4_reload"),
    ("reload_empty", "viewmodel_m4_reload_empty"),
    ("ads_up", "viewmodel_m4_ads_up"),
    ("sprint_in", "viewmodel_m4_sprint_in"),
    ("sprint_loop", "viewmodel_m4_sprint_loop"),
    ("sprint_out", "viewmodel_m4_sprint_out"),
    ("raise", "viewmodel_m4_first_time_pullout"),
    ("pullout", "viewmodel_m4_pullout"),
    ("putaway", "viewmodel_m4_putaway"),
];
/// Field units an inch.
const INCH: f32 = 2.54;
/// Ticks one animation fades into the next.
const FADE: u32 = 6;

// ---------------------------------------------------------------- the file

struct Out(Vec<u8>);

impl Out {
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn f32s(&mut self, v: &[f32]) {
        for f in v {
            self.0.extend(f.to_le_bytes());
        }
    }
    fn text(&mut self, t: &str) {
        self.u32(t.len() as u32);
        self.0.extend(t.as_bytes());
    }
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn u32(&mut self) -> Option<u32> {
        let (v, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*v))
    }
    fn f32(&mut self) -> Option<f32> {
        self.u32().map(f32::from_bits)
    }
    fn f32s<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut out = [0.; N];
        for v in &mut out {
            *v = self.f32()?;
        }
        Some(out)
    }
    fn text(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        let (t, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(String::from_utf8_lossy(t).into_owned())
    }
}

/// Reads the hands, the rifle and the animations out of the zone's first
/// [`ZONE_HEAD`] bytes into the cache file's bytes.
pub fn rig_bytes(zone: &[u8]) -> Result<Vec<u8>, String> {
    let strings = xmodel::script_strings(&zone[..zone.len().min(1 << 18)]);
    let hands = xmodel::model(zone, HANDS.0, &strings).map_err(|e| e.to_string())?;
    let hands_surfaces = xmodel::surfaces(zone, HANDS.1).map_err(|e| e.to_string())?;
    let gun = xmodel::model(zone, GUN.0, &strings).map_err(|e| e.to_string())?;
    let gun_surfaces = xmodel::surfaces(zone, GUN.1).map_err(|e| e.to_string())?;
    let base = hands.bones.len();
    let hang = hands
        .bones
        .iter()
        .position(|b| b.name == GUN_PARENT)
        .ok_or("the hands have no tag_weapon")?;
    let mut o = Out(Vec::new());
    // One skeleton: the hands' bones, then the rifle's.
    o.u32((base + gun.bones.len()) as u32);
    for (b, parent) in hands
        .bones
        .iter()
        .map(|b| (b, b.parent.map_or(-1, |p| p as i32)))
        .chain(
            gun.bones
                .iter()
                .map(|b| (b, b.parent.map_or(hang as i32, |p| (base + p) as i32))),
        )
    {
        o.text(&b.name);
        o.u32(parent as u32);
        o.f32s(&b.rotation);
        o.f32s(&b.translation);
        o.f32s(&b.rest_rotation);
        o.f32s(&b.rest_translation);
    }
    // The meshes, one a picture: the bare rifle, then the hands' surfaces.
    let bare = |bone: &u16| {
        gun.bones
            .get(*bone as usize)
            .is_some_and(|b| GUN_BONES.contains(&b.name.as_str()))
    };
    let mut groups: Vec<(String, u32, Vec<&xmodel::Surface>)> = Vec::new();
    let mut add = |picture: &str, offset: u32, s| match groups
        .iter_mut()
        .find(|(p, o, _)| p == picture && *o == offset)
    {
        Some(g) => g.2.push(s),
        None => groups.push((picture.to_owned(), offset, vec![s])),
    };
    for s in &gun_surfaces {
        if s.indices.is_some() && !s.bones.is_empty() && s.bones.iter().all(bare) {
            add(GUN_PICTURE, base as u32, s);
        }
    }
    for (k, s) in hands_surfaces.iter().enumerate() {
        if s.indices.is_some() {
            let picture = hands.pictures.get(k).cloned().flatten();
            add(picture.as_deref().unwrap_or(HANDS_PICTURE), 0, s);
        }
    }
    o.u32(groups.len() as u32);
    for (picture, offset, surfaces) in &groups {
        o.text(picture);
        let vertices: usize = surfaces.iter().map(|s| s.vertices.len()).sum();
        let indices: usize = surfaces
            .iter()
            .filter_map(|s| s.indices.as_ref())
            .map(Vec::len)
            .sum();
        o.u32(vertices as u32);
        o.u32(indices as u32);
        for s in surfaces {
            for v in &s.vertices {
                o.f32s(&v.position);
                o.f32s(&v.normal);
                o.f32s(&v.uv);
                for b in v.bones {
                    o.u32(b as u32 + offset);
                }
                o.f32s(&v.weights);
            }
        }
        let mut first = 0u32;
        for s in surfaces {
            for i in s.indices.iter().flatten() {
                o.u32(first + *i as u32);
            }
            first += s.vertices.len() as u32;
        }
    }
    // The animations (those the zone has).
    let found: Vec<(&str, xanim::Anim)> = ANIMS
        .iter()
        .filter_map(|(key, name)| match xanim::find(zone, name, &strings) {
            Ok(a) => Some((*key, a)),
            Err(e) => {
                log::warn(&format!("MW2: {e}"));
                None
            }
        })
        .collect();
    o.u32(found.len() as u32);
    for (key, a) in &found {
        o.text(key);
        o.u32(a.frames as u32);
        o.f32s(&[a.framerate]);
        o.u32(a.looping as u32);
        o.u32(a.notes.len() as u32);
        for (name, time) in &a.notes {
            o.text(name);
            o.f32s(&[*time]);
        }
        o.u32(a.bones.len() as u32);
        for t in &a.bones {
            o.text(&t.name);
            o.u32(t.rotation.len() as u32);
            for (frame, q) in &t.rotation {
                o.u32(*frame as u32);
                o.f32s(q);
            }
            o.u32(t.translation.len() as u32);
            for (frame, v) in &t.translation {
                o.u32(*frame as u32);
                o.f32s(v);
            }
        }
    }
    Ok(o.0)
}

// --------------------------------------------------------------- the rig

struct Bone {
    parent: Option<usize>,
    rotation: Quat,
    translation: Vec3,
    /// From the model at rest into the bone's own space.
    from_rest: Mat4,
}

struct Vertex {
    position: Vec3,
    normal: Vec3,
    uv: [f32; 2],
    bones: [u32; 4],
    weights: [f32; 4],
}

struct Part {
    mesh: mesh::Mesh,
    vertices: Vec<Vertex>,
    out: Vec<mesh::Vertex>,
}

struct Track {
    bone: usize,
    rotation: Vec<(f32, Quat)>,
    translation: Vec<(f32, Vec3)>,
}

struct Anim {
    frames: f32,
    framerate: f32,
    looping: bool,
    notes: Vec<(String, f32)>,
    tracks: Vec<Track>,
}

impl Anim {
    /// Its length in ticks (60 a second).
    fn ticks(&self) -> f32 {
        self.frames / self.framerate * 60.
    }
}

/// What MW2 mode tells the view model each tick.
#[derive(Clone, Copy, Default)]
pub struct Input {
    /// A shot left the rifle this tick.
    pub fired: bool,
    /// 0 at the hip .. 1 on the sights.
    pub aim: f32,
    /// A reload began this tick, and whether the magazine was empty.
    pub reload: Option<bool>,
    pub sprinting: bool,
}

pub struct View {
    bones: Vec<Bone>,
    parts: Vec<Part>,
    anims: HashMap<String, Anim>,
    /// The playing animation and its time in ticks.
    playing: String,
    time: f32,
    /// The pose the last animation left, fading out.
    last: Vec<(Quat, Vec3)>,
    fade: u32,
    aim_bone: Option<usize>,
    /// 0 at the hip .. 1 on the sights.
    aim: f32,
}

fn quat(q: [f32; 4]) -> Quat {
    Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
}

impl View {
    /// The view model from the cache and its pictures (name, width, height,
    /// RGBA), its meshes handed to the game. None when a piece is missing.
    pub fn load(pictures: &HashMap<&'static str, (u32, u32, Vec<u8>)>) -> Option<View> {
        let bytes = cache::read(RIG).ok()?;
        let mut i = In(&bytes);
        let mut names = Vec::new();
        let mut bones = Vec::new();
        for _ in 0..i.u32()? {
            names.push(i.text()?);
            let parent = i.u32()? as i32;
            let (rotation, translation) = (quat(i.f32s()?), Vec3::from_array(i.f32s()?));
            let rest =
                Mat4::from_rotation_translation(quat(i.f32s()?), Vec3::from_array(i.f32s()?));
            bones.push(Bone {
                parent: usize::try_from(parent).ok(),
                rotation,
                translation,
                from_rest: rest.inverse(),
            });
        }
        let mut parts = Vec::new();
        for _ in 0..i.u32()? {
            let picture = i.text()?;
            let (vn, inn) = (i.u32()? as usize, i.u32()? as usize);
            let mut vertices = Vec::with_capacity(vn);
            for _ in 0..vn {
                let (position, normal, uv) = (i.f32s()?, i.f32s()?, i.f32s()?);
                let bones = [i.u32()?, i.u32()?, i.u32()?, i.u32()?];
                vertices.push(Vertex {
                    position: Vec3::from_array(position),
                    normal: Vec3::from_array(normal),
                    uv,
                    bones,
                    weights: i.f32s()?,
                });
            }
            let indices: Vec<u32> = (0..inn).map(|_| i.u32()).collect::<Option<_>>()?;
            let Some((w, h, rgba)) = pictures.get(picture.as_str()) else {
                log::warn(&format!(
                    "MW2: the view model's picture {picture} is missing."
                ));
                continue;
            };
            // Only the strap picture's alpha is its coverage.
            let mut rgba = rgba.clone();
            if !picture.contains("alpha") {
                for px in rgba.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
            }
            let out: Vec<mesh::Vertex> = vertices
                .iter()
                .map(|v| mesh::Vertex {
                    position: [0.; 3],
                    normal: [0., 1., 0.],
                    uv: v.uv,
                    color: Color::WHITE,
                })
                .collect();
            match mesh::Mesh::new(&out, &indices, Some((*w, *h, &rgba))) {
                Ok(mesh) => parts.push(Part {
                    mesh,
                    vertices,
                    out,
                }),
                Err(e) => log::warn(&format!(
                    "MW2: the game did not take a view model mesh ({e})."
                )),
            }
        }
        let index = |name: &str| names.iter().position(|n| n == name);
        let mut anims = HashMap::new();
        for _ in 0..i.u32()? {
            let key = i.text()?;
            let (frames, framerate, looping) = (i.u32()? as f32, i.f32()?, i.u32()? != 0);
            let mut notes = Vec::new();
            for _ in 0..i.u32()? {
                notes.push((i.text()?, i.f32()?));
            }
            let mut tracks = Vec::new();
            for _ in 0..i.u32()? {
                let bone = index(&i.text()?);
                let mut rotation = Vec::new();
                for _ in 0..i.u32()? {
                    rotation.push((i.u32()? as f32, quat(i.f32s()?)));
                }
                let mut translation = Vec::new();
                for _ in 0..i.u32()? {
                    translation.push((i.u32()? as f32, Vec3::from_array(i.f32s()?)));
                }
                if let Some(bone) = bone {
                    tracks.push(Track {
                        bone,
                        rotation,
                        translation,
                    });
                }
            }
            anims.insert(
                key,
                Anim {
                    frames: frames.max(1.),
                    framerate,
                    looping,
                    notes,
                    tracks,
                },
            );
        }
        if parts.is_empty() || !anims.contains_key("idle") {
            return None;
        }
        log::info(&format!(
            "MW2: view model loaded ({} bones, {} meshes, {} animations).",
            bones.len(),
            parts.len(),
            anims.len()
        ));
        Some(View {
            last: bones.iter().map(|b| (b.rotation, b.translation)).collect(),
            aim_bone: index("tag_ads"),
            bones,
            parts,
            anims,
            playing: "idle".to_owned(),
            time: 0.,
            fade: 0,
            aim: 0.,
        })
    }

    /// How long a reload's animation is in ticks, and its sound notes as
    /// (ticks from its start, MW2's sound name).
    pub fn reload(&self, empty: bool) -> Option<(u32, Vec<(u32, String)>)> {
        let a = self
            .anims
            .get(if empty { "reload_empty" } else { "reload" })?;
        let ticks = a.ticks();
        let notes = a
            .notes
            .iter()
            .map(|(name, t)| ((t * ticks) as u32, name.clone()))
            .collect();
        Some((ticks.round() as u32, notes))
    }

    fn play(&mut self, name: &str, fade: u32) {
        if !self.anims.contains_key(name) {
            return;
        }
        self.last = self.pose();
        self.fade = fade;
        self.playing = name.to_owned();
        self.time = 0.;
    }

    /// The rifle is raised (entering MW2 mode).
    pub fn raise(&mut self) {
        self.play("raise", 0);
    }

    /// The bones' turns and places from their parents now.
    fn pose(&self) -> Vec<(Quat, Vec3)> {
        let mut pose: Vec<(Quat, Vec3)> = self
            .bones
            .iter()
            .map(|b| (b.rotation, b.translation))
            .collect();
        if let Some(a) = self.anims.get(&self.playing) {
            let frame = (self.time / 60. * a.framerate).min(a.frames);
            sample(a, frame, &mut pose);
        }
        if self.fade > 0 {
            let t = self.fade as f32 / FADE as f32;
            for (p, old) in pose.iter_mut().zip(&self.last) {
                p.0 = p.0.slerp(old.0, t);
                p.1 = p.1.lerp(old.1, t);
            }
        }
        pose
    }

    /// One tick: the animation goes on, or changes with what Sora does.
    pub fn tick(&mut self, input: Input) {
        self.fade = self.fade.saturating_sub(1);
        self.time += 1.;
        let (ticks, looping) = self
            .anims
            .get(&self.playing)
            .map_or((1., true), |a| (a.ticks(), a.looping));
        let ended = self.time >= ticks;
        if ended && looping {
            self.time -= ticks;
        }
        let now = self.playing.clone();
        let now = now.as_str();
        let reloading = now.starts_with("reload") && !ended;
        if let Some(empty) = input.reload {
            self.play(if empty { "reload_empty" } else { "reload" }, FADE);
        } else if input.fired {
            self.play(if input.aim > 0.5 { "ads_fire" } else { "fire" }, 1);
        } else if reloading || (now == "raise" && !ended) {
            // Played to its end.
        } else if input.sprinting {
            match now {
                "sprint_in" if !ended => {}
                "sprint_in" | "sprint_loop" => {
                    if now == "sprint_in" {
                        self.play("sprint_loop", 0);
                    }
                }
                _ => self.play("sprint_in", FADE),
            }
        } else {
            match now {
                "sprint_in" | "sprint_loop" => self.play("sprint_out", 2),
                "idle" => {}
                _ if ended => self.play("idle", FADE),
                _ => {}
            }
        }
        self.aim = input.aim;
    }

    /// Skins the meshes to the pose and draws them from the eye, looking
    /// along `forward` with `right` and `up`.
    pub fn draw(&mut self, eye: Vec3, right: Vec3, up: Vec3, forward: Vec3) {
        let mut pose = self.pose();
        // Aiming: MW2's aim animation moves the bone the hands hang from,
        // as far along it as the aim has come.
        if let (Some(bone), Some(a)) = (self.aim_bone, self.anims.get("ads_up")) {
            let mut aim = vec![pose[bone]];
            let only = Anim {
                frames: a.frames,
                framerate: a.framerate,
                looping: false,
                notes: Vec::new(),
                tracks: a
                    .tracks
                    .iter()
                    .filter(|t| t.bone == bone)
                    .map(|t| Track {
                        bone: 0,
                        rotation: t.rotation.clone(),
                        translation: t.translation.clone(),
                    })
                    .collect(),
            };
            sample(&only, self.aim.clamp(0., 1.) * a.frames, &mut aim);
            pose[bone] = aim[0];
        }
        // Each bone in the model, then from the model at rest to there.
        let mut world: Vec<Mat4> = Vec::with_capacity(self.bones.len());
        for (k, b) in self.bones.iter().enumerate() {
            let local = Mat4::from_rotation_translation(pose[k].0, pose[k].1);
            world.push(match b.parent {
                Some(p) if p < k => world[p] * local,
                _ => local,
            });
        }
        let skin: Vec<Mat4> = world
            .iter()
            .zip(&self.bones)
            .map(|(w, b)| *w * b.from_rest)
            .collect();
        // MW2's x forward, y left, z up into the view's right, up, forward.
        let turn = |v: Vec3| Vec3::new(-v.y, v.z, v.x);
        let light = Vec3::new(-0.35, 0.8, -0.45).normalize();
        for part in &mut self.parts {
            for (v, o) in part.vertices.iter().zip(&mut part.out) {
                let (mut p, mut n) = (Vec3::ZERO, Vec3::ZERO);
                for (bone, weight) in v.bones.iter().zip(v.weights) {
                    if weight > 0.
                        && let Some(m) = skin.get(*bone as usize)
                    {
                        p += m.transform_point3(v.position) * weight;
                        n += m.transform_vector3(v.normal) * weight;
                    }
                }
                let n = turn(n).normalize_or_zero();
                // The game lights no mod mesh: a light over the left
                // shoulder, in the view's own space.
                let shade = ((0.5 + 0.5 * n.dot(light).max(-0.4)) * 255.).clamp(0., 255.) as u8;
                o.position = (turn(p) * INCH).to_array();
                o.normal = n.to_array();
                o.color = Color(shade, shade, shade, 255);
            }
            let _ = part.mesh.update(&part.out);
            let m = Mat4::from_cols(
                right.extend(0.),
                up.extend(0.),
                forward.extend(0.),
                eye.extend(1.),
            );
            let _ = part.mesh.show(&m.to_cols_array(), mesh::FRONT);
        }
    }
}

/// The animation's turns and places at `frame`, written over the pose (a
/// bone with no place keys keeps the pose's).
fn sample(a: &Anim, frame: f32, pose: &mut [(Quat, Vec3)]) {
    for t in &a.tracks {
        let Some(p) = pose.get_mut(t.bone) else {
            continue;
        };
        if let Some(q) = at(&t.rotation, frame, |a, b, f| a.slerp(*b, f)) {
            p.0 = q;
        }
        if let Some(v) = at(&t.translation, frame, |a, b, f| a.lerp(*b, f)) {
            p.1 = v;
        }
    }
}

/// The value at `frame` between the keys around it.
fn at<T: Copy>(keys: &[(f32, T)], frame: f32, mix: impl Fn(&T, &T, f32) -> T) -> Option<T> {
    let (first, last) = (keys.first()?, keys.last()?);
    if frame <= first.0 {
        return Some(first.1);
    }
    if frame >= last.0 {
        return Some(last.1);
    }
    let next = keys.iter().position(|k| k.0 > frame)?;
    let (a, b) = (&keys[next - 1], &keys[next]);
    Some(mix(&a.1, &b.1, (frame - a.0) / (b.0 - a.0).max(1e-6)))
}
