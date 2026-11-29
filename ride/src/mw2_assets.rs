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
use iw4_assets::menu::{self, Window};
use iw4_assets::{Image, Wave, fastfile, font, iwd::Iwd, iwi, wav, xmodel};
use kh2mod::{cache, hud, log, mesh, needs, sound};
use std::collections::HashMap;

const NEED: &str = "mw2";
/// Bump when the list or the cache layout changes: the cache is made again.
const LIST_VERSION: u32 = 6;
const READY: &str = "mw2/ready.txt";
const LANGUAGES: [&str; 8] = [
    "english", "french", "german", "italian", "spanish", "russian", "polish", "japanese",
];
/// The zone with MW2's multiplayer sounds.
const ZONE: &str = "localized_common_mp.ff";
/// The zone with MW2's fonts (their glyph tables; the atlas picture is
/// `gamefonts_pc` in the iwds).
const FONT_ZONE: &str = "localized_code_post_gfx_mp.ff";
/// The zone with MW2's HUD menus (`ui_mp/hud_720`), a menu in them, and
/// how much of the zone around that name holds them all.
const MENU_ZONE: &str = "common_mp.ff";
const MENU_MARK: &[u8] = b"scorebar_hd\0";
const MENU_BEFORE: usize = 0x9000;
const MENU_AFTER: usize = 0x1_6000;
const LAYOUT: &str = "mw2/layout.txt";
/// The rifle in Sora's hands: MW2's M4A1 view model and its surfaces (in
/// the menus' zone), how much of the zone around the surfaces' name holds
/// both, its colour picture, and the bones of the bare rifle (the model
/// carries every attachment too, each on a bone of its own).
const GUN_MODEL: &str = "viewmodel_m4";
const GUN_SURFACES: &str = "viewmodel_m410";
const GUN_BEFORE: usize = 0x2000;
const GUN_AFTER: usize = 0x7_8000;
const GUN_PICTURE: &str = "weapon_m4_short_col";
const GUN_BONES: [&str; 4] = ["j_gun", "j_reload", "tag_clip", "tag_sight_on"];
const GUN: &str = "mw2/model/m4.bin";
/// Field units an inch (MW2's models are in inches).
const INCH: f32 = 2.54;
/// MW2's owner-draw numbers for the items its code draws: the grenade
/// icons, the magazine's bullets, the reserve count, the turning compass
/// and the d-pad's kill-streak slot.
const DRAW_FRAG_ICON: i32 = 103;
const DRAW_FLASH_ICON: i32 = 104;
const DRAW_CLIP: i32 = 117;
const DRAW_STOCK: i32 = 119;
const DRAW_SLOT: i32 = 173;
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
    // weaponbar_hd: the bar (its line and the compass arc), the compass
    // letters and the mask they show through, a round of the magazine, the
    // grenade icons.
    picture("hud_weaponbar"),
    picture("compass_letters"),
    picture("compass_alpha"),
    picture("ammo_counter_riflebullet_mp"),
    picture("hud_us_grenade"),
    picture("hud_us_flashgrenade"),
    // scorebar_hd: the bar, the two score bars with their caps, the team's
    // emblem and the row arrow.
    picture("hud_scorebar"),
    picture("hud_scorebar_topbar_bg"),
    picture("hud_scorebar_topcap_bg"),
    picture("hud_scorebar_topbar"),
    picture("hud_scorebar_topcap"),
    picture("hud_scorebar_bottombar_bg"),
    picture("hud_scorebar_bottomcap_bg"),
    picture("hud_scorebar_bottombar"),
    picture("hud_scorebar_bottomcap"),
    picture("faction_128_rangers"),
    picture("hud_arrow_right"),
    // xpbar_hd.
    picture("720_xpbar_shadow"),
    picture("720_xpbar_empty"),
    picture("720_xpbar_solid"),
    picture("720_xpbar_outline"),
    // The hit marker and the damage overlay.
    picture("damage_feedback"),
    picture("hit_direction"),
    picture("blood_splatter"),
    // Kill streaks: the splash icons and the d-pad slot's icons.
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
    // The rifle's colour picture (worn by its mesh, not a HUD picture).
    picture(GUN_PICTURE),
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
    // Where MW2's HUD menus put their items.
    let menu_zone = format!("zone/{language}/{MENU_ZONE}");
    match needs::File::open(&need_path(&menu_zone))
        .map_err(|e| e.to_string())
        .and_then(|f| fastfile::open(f).map_err(|e| e.to_string()))
        .and_then(|r| {
            fastfile::region(r, MENU_MARK, MENU_BEFORE, MENU_AFTER).map_err(|e| e.to_string())
        }) {
        Ok(Some(region)) => {
            let text = layout_text(&menu::windows(&region));
            cache::write(LAYOUT, text.as_bytes())
                .map_err(|e| format!("The mod's cache could not be written ({e})."))?;
        }
        Ok(None) => log::warn(&format!(
            "MW2: {menu_zone} has no HUD menus; the plain HUD is used."
        )),
        Err(e) => log::warn(&format!("MW2: {menu_zone}: {e}")),
    }
    // The rifle.
    match gun_bytes(&menu_zone) {
        Ok(b) => cache::write(GUN, &b)
            .map_err(|e| format!("The mod's cache could not be written ({e})."))?,
        Err(e) => log::warn(&format!(
            "MW2: the rifle's model was not read ({e}); none is shown."
        )),
    }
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

/// The bare rifle from the zone, as the mod keeps it: the vertex and index
/// counts (u32 each), then a vertex's place, normal and texture place
/// (eight f32) in the view's own space (x right, y up, z forward, field
/// units) and its bone (u32), then the indices (u32 each).
fn gun_bytes(zone: &str) -> Result<Vec<u8>, String> {
    let open = || {
        needs::File::open(&need_path(zone))
            .map_err(|e| e.to_string())
            .and_then(|f| fastfile::open(f).map_err(|e| e.to_string()))
    };
    let head = fastfile::head(open()?, 1 << 18).map_err(|e| e.to_string())?;
    let strings = xmodel::script_strings(&head);
    let mut mark = GUN_SURFACES.as_bytes().to_vec();
    mark.push(0);
    let region = fastfile::region(open()?, &mark, GUN_BEFORE, GUN_AFTER)
        .map_err(|e| e.to_string())?
        .ok_or("the zone has no M4A1 view model")?;
    let bones = xmodel::bones(&region, GUN_MODEL, &strings).map_err(|e| e.to_string())?;
    let surfaces = xmodel::surfaces(&region, GUN_SURFACES).map_err(|e| e.to_string())?;
    let bare = |bone: &u16| {
        bones
            .get(*bone as usize)
            .is_some_and(|b| GUN_BONES.contains(&b.name.as_str()))
    };
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let mut count = 0u32;
    for s in &surfaces {
        let Some(idx) = &s.indices else { continue };
        if s.bones.is_empty() || !s.bones.iter().all(bare) {
            continue;
        }
        for v in &s.vertices {
            // MW2: x forward, y left, z up, in inches.
            let turn = |a: [f32; 3]| [-a[1], a[2], a[0]];
            let (p, n) = (turn(v.position), turn(v.normal));
            for f in [
                p[0] * INCH,
                p[1] * INCH,
                p[2] * INCH,
                n[0],
                n[1],
                n[2],
                v.uv[0],
                v.uv[1],
            ] {
                vertices.extend(f.to_le_bytes());
            }
            vertices.extend((v.bone.unwrap_or(0) as u32).to_le_bytes());
        }
        indices.extend(idx.iter().flat_map(|&i| (count + i as u32).to_le_bytes()));
        count += s.vertices.len() as u32;
    }
    if count == 0 {
        return Err("the M4A1 view model has no surfaces of its own".into());
    }
    let mut out = Vec::with_capacity(8 + vertices.len() + indices.len());
    out.extend(count.to_le_bytes());
    out.extend((indices.len() as u32 / 4).to_le_bytes());
    out.extend(vertices);
    out.extend(indices);
    Ok(out)
}

/// The rifle's mesh from the cache and its picture: lit once by a light
/// over the left shoulder (the game lights no mod mesh), and handed to the
/// game.
fn gun_mesh(picture: (u32, u32, &[u8])) -> Option<mesh::Mesh> {
    let b = cache::read(GUN).ok()?;
    let word = |k: usize| {
        b.get(k..k + 4)
            .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
    };
    let (vn, inn) = (word(0)? as usize, word(4)? as usize);
    let body = b.get(8..8 + vn * 36 + inn * 4)?;
    let light = {
        let l = [-0.35f32, 0.8, -0.45];
        let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        [l[0] / n, l[1] / n, l[2] / n]
    };
    let vertices: Vec<mesh::Vertex> = body[..vn * 36]
        .as_chunks::<36>()
        .0
        .iter()
        .map(|v| {
            let f = |k: usize| f32::from_le_bytes([v[k], v[k + 1], v[k + 2], v[k + 3]]);
            let normal = [f(12), f(16), f(20)];
            let facing = normal[0] * light[0] + normal[1] * light[1] + normal[2] * light[2];
            let shade = ((0.5 + 0.5 * facing.max(-0.4)) * 255.).clamp(0., 255.) as u8;
            mesh::Vertex {
                position: [f(0), f(4), f(8)],
                normal,
                uv: [f(24), f(28)],
                color: kh2mod::Color(shade, shade, shade, 255),
            }
        })
        .collect();
    let indices: Vec<u32> = body[vn * 36..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|i| u32::from_le_bytes(*i))
        .collect();
    // The colour picture's alpha is not its coverage: the rifle is solid.
    let (w, h, rgba) = picture;
    let mut solid = rgba.to_vec();
    for px in solid.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    match mesh::Mesh::new(&vertices, &indices, Some((w, h, &solid))) {
        Ok(m) => Some(m),
        Err(e) => {
            log::warn(&format!(
                "MW2: the game did not take the rifle's mesh ({e})."
            ));
            None
        }
    }
}

/// One HUD item's place as MW2's menus give it: a rectangle in MW2's
/// virtual 640 x 480 screen from an edge or the centre of the screen, and
/// its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub rect: [f32; 4],
    /// MW2's alignments: 8 the left or top edge, 10 the right or bottom,
    /// 2 / 9 the centre, 4 the whole screen.
    pub horizontal: u8,
    pub vertical: u8,
    pub color: [f32; 4],
}

/// Canvas units a virtual unit (the canvas is 720 tall, MW2's screen 480).
pub const UNIT: f32 = 1.5;

impl Slot {
    /// Its rectangle on the canvas (left, top, right, bottom): x, y, w, h.
    pub fn place(&self, canvas: [f32; 4]) -> [f32; 4] {
        let [left, top, right, bottom] = canvas;
        let edge = |align: u8, low: f32, high: f32| match align {
            3 | 10 => high,
            2 | 7 | 9 => (low + high) / 2.,
            _ => low,
        };
        [
            edge(self.horizontal, left, right) + self.rect[0] * UNIT,
            edge(self.vertical, top, bottom) + self.rect[1] * UNIT,
            self.rect[2] * UNIT,
            self.rect[3] * UNIT,
        ]
    }

    pub fn tint(&self, alpha: f32) -> kh2mod::Color {
        let c = |v: f32| (v.clamp(0., 1.) * 255.) as u8;
        kh2mod::Color(
            c(self.color[0]),
            c(self.color[1]),
            c(self.color[2]),
            c(self.color[3] * alpha),
        )
    }
}

/// Picks the HUD's items out of the menus' windows and writes them as
/// lines `name x y w h horizontal vertical r g b a`.
fn layout_text(windows: &[Window]) -> String {
    let named = |name: &str| {
        windows
            .iter()
            .position(|w| w.strings.iter().any(|s| s == name))
    };
    let drawn = |id: i32| {
        windows
            .iter()
            .enumerate()
            .filter(move |(_, w)| w.owner_draw == id)
            .map(|(i, _)| i)
    };
    let mut picks: Vec<(&str, Option<usize>)> = vec![
        ("scorebar", named("hud_scorebar")),
        ("top_bg", named("hud_scorebar_topbar_bg")),
        ("top_cap_bg", named("hud_scorebar_topcap_bg")),
        ("top", named("hud_scorebar_topbar")),
        ("top_cap", named("hud_scorebar_topcap")),
        ("bottom_bg", named("hud_scorebar_bottombar_bg")),
        ("bottom_cap_bg", named("hud_scorebar_bottomcap_bg")),
        ("bottom", named("hud_scorebar_bottombar")),
        ("bottom_cap", named("hud_scorebar_bottomcap")),
        ("winning", named("@MPUI_WINNING_CAPS")),
        ("losing", named("@MPUI_LOSING_CAPS")),
        ("tied", named("@MPUI_TIED_CAPS")),
        ("weaponbar", named("hud_weaponbar")),
        ("clip", drawn(DRAW_CLIP).next()),
        ("stock", drawn(DRAW_STOCK).last()),
        ("frag", drawn(DRAW_FRAG_ICON).last()),
        ("compass", named("compass_letters")),
        ("slot", drawn(DRAW_SLOT).next()),
        ("xpbar", named("720_xpbar_empty")),
        ("xp_fill", named("xpbar_solidfill")),
        ("minimap", named("minimap_map")),
        ("minimap_back", named("minimap_border")),
    ];
    // The flash icons: the last two of their stack (a pair is carried).
    let flash: Vec<usize> = drawn(DRAW_FLASH_ICON).collect();
    if flash.len() >= 2 {
        picks.push(("flash_back", Some(flash[flash.len() - 2])));
    }
    picks.push(("flash", flash.last().copied()));
    // After the bars: the emblem's square. After the status texts: the
    // row's arrow, then the score's text.
    let after = |from: Option<usize>, test: &dyn Fn(&Window) -> bool| {
        let from = from?;
        windows[from + 1..]
            .iter()
            .take(8)
            .position(test)
            .map(|k| from + 1 + k)
    };
    picks.push((
        "emblem",
        after(named("hud_scorebar_bottomcap"), &|w| {
            w.rect[2] > 30. && w.rect[2] == w.rect[3]
        }),
    ));
    let arrow = after(named("@MPUI_TIED_CAPS"), &|w| {
        w.rect[2] > 8. && w.rect[2] == w.rect[3]
    });
    picks.push(("score_arrow", arrow));
    picks.push((
        "score",
        after(arrow, &|w| w.rect[2] < 2. && w.color == [1.; 4]),
    ));
    // The slot's key label: the item after the slot, in its place.
    let slot = drawn(DRAW_SLOT).next();
    picks.push(("slot_key", after(slot, &|w| w.owner_draw == 0)));
    let mut text = String::new();
    for (name, at) in picks {
        let Some(w) = at.map(|i| &windows[i]) else {
            log::warn(&format!(
                "MW2: the HUD menus have no {name}; it is left out."
            ));
            continue;
        };
        let [x, y, ww, h] = w.rect;
        let [r, g, b, a] = w.color;
        text.push_str(&format!(
            "{name} {x} {y} {ww} {h} {} {} {r} {g} {b} {a}\n",
            w.horizontal, w.vertical
        ));
    }
    text
}

fn read_layout() -> HashMap<String, Slot> {
    let mut out = HashMap::new();
    let Ok(bytes) = cache::read(LAYOUT) else {
        return out;
    };
    for line in String::from_utf8_lossy(&bytes).lines() {
        let mut parts = line.split(' ');
        let Some(name) = parts.next() else { continue };
        let v: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
        if v.len() == 10 {
            out.insert(
                name.to_owned(),
                Slot {
                    rect: [v[0], v[1], v[2], v[3]],
                    horizontal: v[4] as u8,
                    vertical: v[5] as u8,
                    color: [v[6], v[7], v[8], v[9]],
                },
            );
        }
    }
    out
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
    layout: HashMap<String, Slot>,
    /// The rifle in the view's own space (x right, y up, z forward).
    gun: Option<mesh::Mesh>,
    /// How much of the compass letters shows at each angle of the upper
    /// half-circle (-90 to 90 degrees from straight up), from MW2's mask.
    compass_mask: Vec<f32>,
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
            if p.name == "compass_alpha" {
                // A mask, never drawn: read how much of the ring it lets
                // through at the letters' radius (three quarters of the way
                // out), angle by angle.
                let px = &b[8..];
                let (cx, cy, r) = (w as f32 / 2., h as f32 / 2., w as f32 * 0.375);
                self.compass_mask = (0..=36)
                    .map(|i| {
                        let phi = (-90. + i as f32 * 5.).to_radians();
                        let x = (cx + phi.sin() * r).clamp(0., w as f32 - 1.) as usize;
                        let y = (cy - phi.cos() * r).clamp(0., h as f32 - 1.) as usize;
                        let o = (y * w as usize + x) * 4;
                        px.get(o..o + 4)
                            .map_or(0., |p| p[0] as f32 / 255. * p[3] as f32 / 255.)
                    })
                    .collect();
                continue;
            }
            if p.name == GUN_PICTURE {
                self.gun = gun_mesh((w, h, &b[8..]));
                continue;
            }
            if p.name == "720_xpbar_solid" {
                // MW2 uses this one as the shape the XP fill shows through:
                // keep its lit pixels as a white shape for the fill's colour.
                let mut shape = b[8..].to_vec();
                for px in shape.as_chunks_mut::<4>().0 {
                    let lit = px[0].max(px[1]).max(px[2]) >= 20;
                    *px = [255, 255, 255, if lit { px[3] } else { 0 }];
                }
                if let Some(t) = hud::Texture::new(w, h, &shape) {
                    self.pictures.insert(p.name, Picture { texture: t });
                }
                continue;
            }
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
        self.layout = read_layout();
        if !self.sounds.is_empty() || !self.pictures.is_empty() {
            log::info(&format!(
                "MW2: {} sounds, {} HUD pictures and {} HUD places loaded.",
                self.sounds.values().map(Vec::len).sum::<usize>(),
                self.pictures.len(),
                self.layout.len()
            ));
        }
    }

    /// MW2's rifle, when the install had it and the game took it.
    pub fn gun(&self) -> Option<mesh::Mesh> {
        self.gun
    }

    /// Where a HUD item goes, from MW2's menus (None: not in them).
    pub fn slot(&self, name: &str) -> Option<Slot> {
        self.layout.get(name).copied()
    }

    /// MW2's compass mask at an angle from straight up (radians, -pi/2 to
    /// pi/2): 0 hidden .. 1 shown.
    pub fn compass_mask(&self, phi: f32) -> f32 {
        if self.compass_mask.is_empty() {
            return 1.;
        }
        let at = ((phi.to_degrees() + 90.) / 5.).clamp(0., (self.compass_mask.len() - 1) as f32);
        let (i, f) = (at.floor() as usize, at.fract());
        let next = (i + 1).min(self.compass_mask.len() - 1);
        self.compass_mask[i] * (1. - f) + self.compass_mask[next] * f
    }

    /// Text in one of MW2's fonts with its baseline at `y`, as MW2's menus
    /// place text; `size` is the font's full height in canvas units.
    #[allow(clippy::too_many_arguments)]
    pub fn text_on(
        &self,
        font: &str,
        x: f32,
        y: f32,
        size: f32,
        color: kh2mod::Color,
        align: f32,
        text: &str,
    ) -> bool {
        let Some(f) = self.fonts.get(font) else {
            return false;
        };
        self.text(
            font,
            x,
            y - f.ascent * size / f.pixel_height,
            size,
            color,
            align,
            text,
        )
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
