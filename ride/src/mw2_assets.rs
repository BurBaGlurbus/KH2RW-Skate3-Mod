//! MW2 mode's sounds and HUD art, from the player's own Modern Warfare 2
//! (2009) install folder (the mod's optional `mw2` need, read-only).
//!
//! The first start with the folder chosen reads only the listed sounds and
//! pictures, decodes them, and keeps them in the mod's cache under `mw2/`
//! (`mw2/sound/<name>.pcm`, `mw2/hud/<name>.rgba`); later starts read the
//! cache. Without the folder MW2 mode stays silent with its plain HUD.
//!
//! Where each one is (checked in the PC install): the rifle, reload, hit
//! marker, footstep and breathing sounds are loaded sounds in
//! `zone\<language>\localized_common_mp.ff`; the kill-streak stingers and
//! the announcer's and squad's voices are streamed wavs in the iwds
//! (`main\iw_NN.iwd`, `main\localized_<language>_iwNN.iwd`); the HUD
//! pictures are `images\*.iwi` in the iwds.

use iw4_assets::font::{Font, Glyph};
use iw4_assets::{Image, Wave, fastfile, font, iwd::Iwd, iwi, wav};
use kh2mod::{cache, hud, log, needs, sound};
use std::collections::HashMap;

const NEED: &str = "mw2";
/// Bump when the list or the cache layout changes: the cache is made again.
const LIST_VERSION: u32 = 4;
const READY: &str = "mw2/ready.txt";
const LANGUAGES: [&str; 8] = [
    "english", "french", "german", "italian", "spanish", "russian", "polish", "japanese",
];
/// The zone with MW2's multiplayer sounds.
const ZONE: &str = "localized_common_mp.ff";
/// The zone with MW2's fonts (their glyph tables; the atlas picture is
/// `gamefonts_pc` in the iwds).
const FONT_ZONE: &str = "localized_code_post_gfx_mp.ff";
/// The HUD's fonts: the ammo count's, the messages', the small hints'.
pub const FONTS: [&str; 3] = [
    "fonts/hudBigFont",
    "fonts/objectiveFont",
    "fonts/hudSmallFont",
];

/// Where a piece comes from.
#[derive(Clone, Copy)]
enum From {
    /// A loaded sound in the zone, by its name there.
    Zone(&'static str),
    /// A streamed wav in an iwd, by its path there.
    Wav(&'static str),
    /// A picture in an iwd (`images/<name>.iwi`).
    Picture(&'static str),
}

/// A sound's name in the mod and its parts (one is picked at random each
/// time it plays).
struct Piece {
    name: &'static str,
    from: From,
}

const fn zone(name: &'static str, path: &'static str) -> Piece {
    Piece {
        name,
        from: From::Zone(path),
    }
}
const fn wav(name: &'static str, path: &'static str) -> Piece {
    Piece {
        name,
        from: From::Wav(path),
    }
}
const fn picture(name: &'static str) -> Piece {
    Piece {
        name,
        from: From::Picture(name),
    }
}

/// The sounds. Several with one name are variations of one sound.
const SOUNDS: &[Piece] = &[
    // The M4A1: MW2's player shot is its close stereo layer and a longer
    // mono tail.
    zone("fire", "weapons/m4/weap_m4_slst_1c4.wav"),
    zone("fire_tail", "weapons/m4/weap_m4_slmn_10.wav"),
    zone("dry_fire", "weapons/weap_dryfire_rifle.wav"),
    zone("reload_lift", "foley/wpfoly_m4reload_lift_v10.wav"),
    zone("reload_out", "foley/wpfoly_m4reload_clipout_v10.wav"),
    zone("reload_in", "foley/wpfoly_m4reload_clipin_v10.wav"),
    zone("reload_bolt", "foley/wpfoly_m4reload_chamber_v10.wav"),
    zone("raise", "misc/wpnarm_2.wav"),
    zone("hit_marker", "misc/mp_hit_indication_3c.wav"),
    zone("ads_in", "foley/foly_gear_rattle1.wav"),
    zone("ads_out", "foley/foly_gear_rattle2.wav"),
    zone("step", "footsteps/foot_stone01.wav"),
    zone("step", "footsteps/foot_stone02.wav"),
    zone("step", "footsteps/foot_stone03.wav"),
    zone("step", "footsteps/foot_stone04.wav"),
    zone("gear", "foley/foly_gear_rattle_walk1.wav"),
    zone("gear", "foley/foly_gear_rattle_walk2.wav"),
    zone("gear", "foley/foly_gear_rattle_walk3.wav"),
    zone("jump", "foley/foly_gear_rattle3.wav"),
    zone("land", "footsteps/land_stone.wav"),
    zone("sprint_breath", "misc/mrk_sprintbreathing4.wav"),
    zone("sprint_breath", "misc/mrk_sprintbreathing5.wav"),
    zone("hurt_breath", "misc/mrk_breathing_hurt10.wav"),
    zone("hurt_breath", "misc/mrk_breathing_hurt11.wav"),
    zone("hurt_breath", "misc/mrk_breathing_hurt12.wav"),
    zone("hurt_breath", "misc/mrk_breathing_hurt13.wav"),
    zone("heartbeat", "weapons/foley/mrk_heartbeat_01.wav"),
    zone("better_breath", "misc/mrk_breathing_better10.wav"),
    zone("death", "bodyfalls/bodyfall_dirt01.wav"),
    // Kill-streak rewards in use: the laptop call-in, the UAV's radar
    // ping, the Care Package's marker smoke and landing, the Predator's
    // launch, boost and blast.
    zone("call_in", "foley/wpfoly_uav_control_unit_pullout.wav"),
    zone("uav_ping", "user_interface/ui_motiontracker_ping1.wav"),
    zone("care_smoke", "weapons/grenade/grenade_smoke_st_2d.wav"),
    zone("care_drop", "footsteps/land_metal.wav"),
    zone(
        "predator_launch",
        "weapons/javelin/weap_javelin_ignition_v1.wav",
    ),
    zone(
        "predator_boost",
        "weapons/javelin/weap_javelin_ignition_dist_v1.wav",
    ),
    zone("explosion", "explosions/exp_105mm_boom1.wav"),
    // Kill streak earned: the stinger, then the announcer.
    wav("earned_uav", "sound/mp/mp_killstrk_radar.wav"),
    wav("earned_care", "sound/mp/mp_killstrk_carepackage.wav"),
    wav("earned_predator", "sound/mp/mp_killstrk_hellfire.wav"),
    wav(
        "vo_earned_uav",
        "sound/battlechatter/US/MP/US_1mc_achieve_uav_01.wav",
    ),
    wav(
        "vo_earned_care",
        "sound/battlechatter/US/MP/US_1mc_achieve_carepackage_01.wav",
    ),
    wav(
        "vo_earned_predator",
        "sound/battlechatter/US/MP/US_1mc_achieve_predator_01.wav",
    ),
    wav(
        "vo_use_uav",
        "sound/battlechatter/US/MP/US_1mc_use_uav_01.wav",
    ),
    wav(
        "vo_use_care",
        "sound/battlechatter/US/MP/US_1mc_use_carepackage_01.wav",
    ),
    wav(
        "vo_use_predator",
        "sound/battlechatter/US/MP/US_1mc_use_predator_01.wav",
    ),
    // The squad's call-outs: Donald speaks with the Rangers' voice (US),
    // Goofy with the SEALs' (NS).
    wav(
        "donald_reload",
        "sound/battlechatter/US/mp/US_1_inform_reloading_generic_01.wav",
    ),
    wav(
        "donald_reload",
        "sound/battlechatter/US/mp/US_1_inform_reloading_generic_02.wav",
    ),
    wav(
        "donald_reload",
        "sound/battlechatter/US/mp/US_1_inform_reloading_generic_03.wav",
    ),
    wav(
        "donald_contact",
        "sound/battlechatter/US/mp/US_1_contact_01.wav",
    ),
    wav(
        "donald_contact",
        "sound/battlechatter/US/mp/US_1_threat_infantry_generic_01.wav",
    ),
    wav(
        "donald_kill",
        "sound/battlechatter/US/mp/US_1_inform_killfirm_infantry_01.wav",
    ),
    wav(
        "donald_kill",
        "sound/battlechatter/US/mp/US_1_inform_killfirm_infantry_02.wav",
    ),
    wav(
        "donald_kill",
        "sound/battlechatter/US/mp/US_1_inform_killfirm_infantry_03.wav",
    ),
    wav(
        "goofy_reload",
        "sound/battlechatter/NS/mp/NS_1_inform_reloading_generic_01.wav",
    ),
    wav(
        "goofy_reload",
        "sound/battlechatter/NS/mp/NS_1_inform_reloading_generic_02.wav",
    ),
    wav(
        "goofy_reload",
        "sound/battlechatter/NS/mp/NS_1_inform_reloading_generic_03.wav",
    ),
    wav(
        "goofy_contact",
        "sound/battlechatter/NS/mp/NS_1_contact_01.wav",
    ),
    wav(
        "goofy_contact",
        "sound/battlechatter/NS/mp/NS_1_threat_infantry_generic_01.wav",
    ),
    wav(
        "goofy_kill",
        "sound/battlechatter/NS/mp/NS_1_inform_killfirm_infantry_01.wav",
    ),
    wav(
        "goofy_kill",
        "sound/battlechatter/NS/mp/NS_1_inform_killfirm_infantry_02.wav",
    ),
    wav(
        "goofy_kill",
        "sound/battlechatter/NS/mp/NS_1_inform_killfirm_infantry_03.wav",
    ),
];

/// The HUD pictures (names as in the iwds' `images/`).
const PICTURES: &[Piece] = &[
    // Bottom right: the weapon bar (its line and the compass arc), the
    // compass letters, the grenade icons.
    picture("hud_weaponbar"),
    picture("compass_letters"),
    picture("hud_us_grenade"),
    picture("hud_us_flashgrenade"),
    // The hit marker and the damage overlay.
    picture("damage_feedback"),
    picture("hit_direction"),
    picture("blood_splatter"),
    // Kill streaks: the splash icons and the waiting reward's d-pad icon.
    picture("specialty_uav"),
    picture("specialty_care_package"),
    picture("specialty_predator_missile"),
    picture("dpad_ks_uav"),
    picture("dpad_care_package"),
    picture("dpad_hellfire_missile"),
    // The kill feed's weapon icon.
    picture("hud_m4carbine"),
    // The fonts' atlas.
    picture("gamefonts_pc"),
    // The minimap's sweep and pings.
    picture("compass_radarline"),
    picture("compassping_player"),
    picture("compassping_enemyfiring"),
];

fn sound_cache(name: &str, i: usize) -> String {
    format!("mw2/sound/{name}_{i}.pcm")
}
fn picture_cache(name: &str) -> String {
    format!("mw2/hud/{name}.rgba")
}
fn font_cache(name: &str) -> String {
    format!("mw2/font/{}.bin", name.trim_start_matches("fonts/"))
}

fn need_path(path: &str) -> String {
    format!("{NEED}/{}", path.replace('\\', "/"))
}

fn exists(path: &str) -> bool {
    needs::size(&need_path(path)).is_ok()
}

/// Prepares the cache from the install when it is not ready yet. `Ok(false)`:
/// no folder chosen (MW2 mode stays silent and plain).
pub fn prepare() -> Result<bool, String> {
    // A folder need has no size of its own: "not there" until it is chosen
    // (an older game without folder needs: not there either).
    if matches!(needs::size(NEED), Err(kh2mod::Error::Missing)) {
        return Ok(false);
    }
    let Some(language) = LANGUAGES
        .iter()
        .find(|l| exists(&format!("zone/{l}/{ZONE}")))
        .copied()
    else {
        if exists("iw4sp.exe") || exists("iw4mp.exe") || exists("main/iw_00.iwd") {
            return Err(format!("This MW2 install has no zone\\<language>\\{ZONE}."));
        }
        return Err("The chosen MW2 folder is not a Modern Warfare 2 (2009) install (no main or zone folder).".into());
    };
    let zone_path = format!("zone/{language}/{ZONE}");
    let zone_size = needs::size(&need_path(&zone_path)).unwrap_or(0);
    let identity = format!("mw2 v{LIST_VERSION} {language} {zone_size}");
    if cache::read(READY).is_ok_and(|b| b == identity.as_bytes()) {
        return Ok(true);
    }
    log::info("Reading MW2's sounds and HUD art from your install (once)...");
    let _ = cache::delete("mw2");
    let mut missing = Vec::new();
    // Loaded sounds from the zone, in one pass.
    let mut wanted: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, p) in SOUNDS.iter().enumerate() {
        if let From::Zone(path) = p.from {
            wanted.entry(path).or_default().push(i);
        }
    }
    let file =
        needs::File::open(&need_path(&zone_path)).map_err(|e| format!("{zone_path}: {e}"))?;
    let stream = fastfile::open(file).map_err(|e| format!("{zone_path}: {e}"))?;
    let names: Vec<&str> = wanted.keys().copied().collect();
    let mut write_error = None;
    let not_found = fastfile::loaded_sounds(stream, &names, |name, wave| {
        for &i in wanted.get(name).into_iter().flatten() {
            if let Err(e) = write_sound(i, &wave) {
                write_error = Some(e);
                return false;
            }
        }
        true
    })
    .map_err(|e| format!("{zone_path}: {e}"))?;
    if let Some(e) = write_error {
        return Err(e);
    }
    missing.extend(not_found.iter().map(|k| k.to_string()));
    // The fonts' glyph tables.
    let font_zone = format!("zone/{language}/{FONT_ZONE}");
    match needs::File::open(&need_path(&font_zone))
        .map_err(|e| e.to_string())
        .and_then(|f| fastfile::open(f).map_err(|e| e.to_string()))
        .and_then(|mut r| {
            let mut z = Vec::new();
            std::io::Read::read_to_end(&mut r, &mut z).map_err(|e| e.to_string())?;
            Ok(z)
        }) {
        Ok(z) => {
            for name in FONTS {
                match font::find(&z, name) {
                    Ok(f) => cache::write(&font_cache(name), &f.to_bytes())
                        .map_err(|e| format!("The mod's cache could not be written ({e})."))?,
                    Err(e) => log::warn(&format!("MW2: {e}")),
                }
            }
        }
        Err(e) => log::warn(&format!("MW2: {font_zone}: {e}")),
    }
    // Streamed sounds and pictures from the iwds.
    let mut archives = Vec::new();
    for n in 0..16 {
        for path in [
            format!("main/iw_{n:02}.iwd"),
            format!("main/localized_{language}_iw{n:02}.iwd"),
        ] {
            if !exists(&path) {
                continue;
            }
            let file = needs::File::open(&need_path(&path)).map_err(|e| format!("{path}: {e}"))?;
            archives.push((
                path.clone(),
                Iwd::open(file).map_err(|e| format!("{path}: {e}"))?,
            ));
        }
    }
    if archives.is_empty() {
        return Err("This MW2 install has no main\\iw_00.iwd.".into());
    }
    let mut read = |inner: &str| -> Option<Vec<u8>> {
        for (path, a) in archives.iter_mut() {
            if let Some(e) = a.find(inner).cloned() {
                return match a.read(&e) {
                    Ok(b) => Some(b),
                    Err(err) => {
                        log::warn(&format!("MW2: {path} {inner}: {err}"));
                        None
                    }
                };
            }
        }
        None
    };
    for (i, p) in SOUNDS.iter().enumerate() {
        if let From::Wav(path) = p.from {
            match read(path).map(|b| wav::decode(&b)) {
                Some(Ok(wave)) => write_sound(i, &wave)?,
                Some(Err(e)) => log::warn(&format!("MW2: {path}: {e}")),
                None => missing.push(path.to_owned()),
            }
        }
    }
    for p in PICTURES {
        if let From::Picture(name) = p.from {
            let path = format!("images/{name}.iwi");
            match read(&path).map(|b| iwi::decode(&b)) {
                Some(Ok(img)) => write_picture(p.name, &img)?,
                Some(Err(e)) => log::warn(&format!("MW2: {path}: {e}")),
                None => missing.push(path),
            }
        }
    }
    if !missing.is_empty() {
        log::warn(&format!(
            "MW2: not in this install, left out: {}",
            missing.join(", ")
        ));
    }
    cache::write(READY, identity.as_bytes())
        .map_err(|e| format!("The mod's cache could not be written ({e})."))?;
    log::info(&format!(
        "MW2 sounds and HUD art ready ({} MB in the cache).",
        cache::used() >> 20
    ));
    Ok(true)
}

fn write_sound(i: usize, w: &Wave) -> Result<(), String> {
    let mut b = Vec::with_capacity(8 + w.samples.len() * 2);
    b.extend(w.channels.to_le_bytes());
    b.extend([0, 0]);
    b.extend(w.rate.to_le_bytes());
    for s in &w.samples {
        b.extend(s.to_le_bytes());
    }
    let p = &SOUNDS[i];
    let n = SOUNDS[..i].iter().filter(|q| q.name == p.name).count();
    cache::write(&sound_cache(p.name, n), &b)
        .map_err(|e| format!("The mod's cache could not be written ({e})."))
}

fn write_picture(name: &str, img: &Image) -> Result<(), String> {
    let mut b = Vec::with_capacity(8 + img.rgba.len());
    b.extend(img.width.to_le_bytes());
    b.extend(img.height.to_le_bytes());
    b.extend(&img.rgba);
    cache::write(&picture_cache(name), &b)
        .map_err(|e| format!("The mod's cache could not be written ({e})."))
}

/// A HUD picture on the GPU.
#[derive(Clone, Copy)]
pub struct Picture {
    pub texture: hud::Texture,
}

/// A font ready to draw: its glyphs by character.
struct HudFont {
    pixel_height: f32,
    /// The baseline below the text's top, in font pixels.
    ascent: f32,
    glyphs: HashMap<u16, Glyph>,
}

/// The sounds, pictures and fonts, uploaded to the game on first use.
#[derive(Default)]
pub struct Assets {
    sounds: HashMap<&'static str, Vec<sound::Sound>>,
    pictures: HashMap<&'static str, Picture>,
    fonts: HashMap<&'static str, HudFont>,
    uploaded: bool,
    rng: u32,
}

impl Assets {
    /// Uploads what the cache holds (once).
    pub fn upload(&mut self) {
        if self.uploaded {
            return;
        }
        self.uploaded = true;
        self.rng = kh2mod::random_seed() as u32 | 1;
        let mut count: HashMap<&str, usize> = HashMap::new();
        for p in SOUNDS {
            let n = count.entry(p.name).or_default();
            let i = *n;
            *n += 1;
            let Ok(b) = cache::read(&sound_cache(p.name, i)) else {
                continue;
            };
            if b.len() < 8 {
                continue;
            }
            let channels = u16::from_le_bytes([b[0], b[1]]);
            let rate = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            let samples: Vec<i16> = b[8..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| i16::from_le_bytes(*s))
                .collect();
            if let Some(s) = sound::Sound::new(channels, rate, &samples, None) {
                self.sounds.entry(p.name).or_default().push(s);
            }
        }
        for p in PICTURES {
            let Ok(b) = cache::read(&picture_cache(p.name)) else {
                continue;
            };
            if b.len() < 8 {
                continue;
            }
            let w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let h = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            if let Some(t) = hud::Texture::new(w, h, &b[8..]) {
                self.pictures.insert(p.name, Picture { texture: t });
            }
        }
        for name in FONTS {
            let Some(f) = cache::read(&font_cache(name))
                .ok()
                .and_then(|b| Font::from_bytes(name, &b))
            else {
                continue;
            };
            let glyphs: HashMap<u16, Glyph> = f.glyphs.iter().map(|g| (g.letter, *g)).collect();
            // The capitals' tops, as far above the baseline as they reach.
            let ascent = glyphs
                .get(&(b'H' as u16))
                .map_or(f.pixel_height as f32 * 0.75, |g| -(g.y0 as f32));
            self.fonts.insert(
                name,
                HudFont {
                    pixel_height: f.pixel_height as f32,
                    ascent,
                    glyphs,
                },
            );
        }
        if !self.sounds.is_empty() || !self.pictures.is_empty() {
            log::info(&format!(
                "MW2: {} sounds and {} HUD pictures loaded.",
                self.sounds.values().map(Vec::len).sum::<usize>(),
                self.pictures.len()
            ));
        }
    }

    /// Text in one of MW2's fonts ([`FONTS`]) with its top-left at (x, y),
    /// `size` canvas units for the font's full height; `align` 0 left of x,
    /// 0.5 centred, 1 right. False when the font is not there.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &self,
        font: &str,
        x: f32,
        y: f32,
        size: f32,
        color: kh2mod::Color,
        align: f32,
        text: &str,
    ) -> bool {
        let (Some(f), Some(atlas)) = (self.fonts.get(font), self.pictures.get("gamefonts_pc"))
        else {
            return false;
        };
        let scale = size / f.pixel_height;
        let space = f
            .glyphs
            .get(&(b' ' as u16))
            .map_or(f.pixel_height * 0.3, |g| g.advance as f32);
        let width: f32 = text
            .chars()
            .map(|c| {
                f.glyphs
                    .get(&(c as u32 as u16))
                    .map_or(space, |g| g.advance as f32)
            })
            .sum::<f32>()
            * scale;
        let mut pen = x - width * align;
        // The capitals' tops at y.
        let baseline = y + f.ascent * scale;
        let mut vertices = Vec::with_capacity(text.len() * 6);
        for c in text.chars() {
            let Some(g) = f.glyphs.get(&(c as u32 as u16)) else {
                pen += space * scale;
                continue;
            };
            if g.width > 0 && g.height > 0 {
                let (gx, gy) = (pen + g.x0 as f32 * scale, baseline + g.y0 as f32 * scale);
                let (gw, gh) = (g.width as f32 * scale, g.height as f32 * scale);
                let [s0, t0, s1, t1] = g.uv;
                let v = |x: f32, y: f32, u: f32, v: f32| hud::Vertex { x, y, u, v, color };
                vertices.extend([
                    v(gx, gy, s0, t0),
                    v(gx + gw, gy, s1, t0),
                    v(gx, gy + gh, s0, t1),
                    v(gx + gw, gy, s1, t0),
                    v(gx + gw, gy + gh, s1, t1),
                    v(gx, gy + gh, s0, t1),
                ]);
            }
            pen += g.advance as f32 * scale;
        }
        if !vertices.is_empty() {
            hud::triangles(Some(atlas.texture), &vertices, false);
        }
        true
    }

    pub fn picture(&self, name: &str) -> Option<Picture> {
        self.pictures.get(name).copied()
    }

    /// Plays one of the sound's variations; None when it is not there.
    pub fn play(&mut self, name: &str, gain: f32, pan: f32) -> Option<sound::Voice> {
        let list = self.sounds.get(name)?;
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        let s = list[self.rng as usize % list.len()];
        (gain > 0.).then(|| s.play(gain.min(4.), 1., pan.clamp(-1., 1.)))
    }
}
