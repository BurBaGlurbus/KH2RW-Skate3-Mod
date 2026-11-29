//! Skate 3 riding for Kingdom Hearts II Re:Written, as a code mod.
//!
//! Terms for every code mod (KH2FinalRewrite docs/modding/MOD-TERMS.md):
//! open source, always free, never another game's files. This mod is
//! GPL-3.0-only (it carries SK8-ENGINE/skate-3-rust-engine code) and reads
//! Skate 3 from the player's own disc image (`needs`), once, into its cache.
//!
//! J (or L3) in the field: Sora gets on Skate 3's skateboard, on the room's
//! own collision. Skate 3's simulation steps each tick, Sora follows the
//! rider's root and takes the rider's pose, and Skate 3's gameplay camera
//! takes the view. J again, or leaving the area, gets off.
//!
//! Skate 3's own sounds for the skater (its audio runtime, fed by the sim)
//! play on the mod's stream, and Skate 3's trick and score display is drawn
//! over the game.

mod board;
mod disc;
mod marker;
mod mw2;
mod mw2_arms;
mod mw2_assets;
mod mw2_view;
mod options;
mod rig;
mod score;

use bevy::math::{Mat4, Quat, Vec3};
use kh2mod::input::{Axis, Button, Key};
use kh2mod::prelude::*;
use kh2mod::{camera, control, sound, world};
use skate_sim::host_audio::{SkaterAudio, SkaterStream};
use skate_sim::host_hud::ScoreHud;
use skate_sim::{Difficulty, Sim, SimTerrain, XboxState};
use std::path::Path;

/// The asset root the engine reads (a virtual folder over the cache).
const ROOT: &str = "c";
/// Field units per Skate 3 metre.
const UNITS: f32 = 100.;
/// The long tick a ride's start may take: moving the preloaded skater onto
/// the room's collision (quick), or building him when the preload failed.
const START_MS: u32 = 4000;
/// Sound kept waiting on the stream (frames at 48 kHz): 50 ms.
const SOUND_AHEAD: usize = 2400;
/// Where the preloaded skater waits between rides: a floor at the origin.
const WAITING_FLOOR: f32 = 50.;

enum State {
    Off,
    /// The ride starts next tick (allowed to be a long one).
    Starting,
    Riding,
}

/// Skate 3, loaded once (at the game's start) and kept for every ride: a
/// ride only moves the skater onto the room's collision.
struct Skate {
    sim: Sim,
    rest: Vec<Mat4>,
    /// Built on the first ride (Sora's skeleton is read in the field).
    rig: Option<Option<rig::Rig>>,
    /// The skater's sounds (None: silent).
    audio: Option<SkaterAudio>,
    stream: Option<SkaterStream>,
    /// Skate 3's trick and score display (None: not shown).
    display: Option<ScoreHud>,
    /// Its pictures, uploaded on the first ride.
    pictures: Option<score::Pictures>,
    session: marker::Session,
    /// KH2's skateboard on Skate 3's, and its hits on enemies.
    board: board::Board,
}

struct SkateMod {
    /// Skating's settings (the camp menu's Abilities list), read each tick.
    options: options::Skating,
    /// MW2 mode (first person, shooting Heartless, kill streaks, minimap).
    mw2: mw2::Mw2,
    /// Test runs only: a cache file `test-ride.txt` with the tick to get on
    /// (and push from then on), for unattended checks without a keyboard.
    test_start: Option<u64>,
    /// Test runs only: a cache file `test-mw2.txt` with the tick from which
    /// to enter MW2 mode (once), which then aims at the nearest Heartless, fires and uses
    /// its kill-streak rewards by itself.
    test_mw2: Option<u64>,
    state: State,
    prepared: bool,
    /// None until loaded (or when loading failed: the next ride tries again).
    skate: Option<Box<Skate>>,
    /// The "ready" line is still to show on the first field tick.
    greet: bool,
    /// A line on the screen and its ticks left.
    notice: Option<(String, u32)>,
}

fn say(m: &mut SkateMod, text: &str) {
    log::info(text);
    m.notice = Some((text.to_owned(), 300));
}

impl Mod for SkateMod {
    fn init() -> Result<Self, String> {
        disc::install_cache_files();
        let test_start = kh2mod::cache::read("test-ride.txt")
            .ok()
            .and_then(|b| String::from_utf8_lossy(&b).trim().parse().ok());
        let test_mw2 = kh2mod::cache::read("test-mw2.txt")
            .ok()
            .and_then(|b| String::from_utf8_lossy(&b).trim().parse().ok());
        let mut m = SkateMod {
            options: options::Skating::read(),
            mw2: mw2::Mw2::default(),
            test_start,
            test_mw2,
            state: State::Off,
            prepared: false,
            skate: None,
            greet: false,
            notice: None,
        };
        // MW2 mode's sounds and HUD art, from the player's MW2 folder when
        // chosen (optional: without it MW2 mode is silent and plain).
        match mw2_assets::prepare() {
            Ok(true) => m.mw2.use_install(),
            Ok(false) => log::info("No MW2 folder chosen: MW2 mode is silent, with a plain HUD."),
            Err(e) => log::warn(&format!("MW2 mode's sounds and HUD art are off: {e}")),
        }
        match disc::prepare(Path::new(ROOT)) {
            Ok(()) => m.prepared = true,
            Err(e) => say(&mut m, &e),
        }
        if m.prepared {
            // The mod starts beside the game (the title screen keeps going),
            // so everything slow happens here and no ride waits for it.
            log::info("Preloading Skate 3 (the skater, sounds and trick display)...");
            match load() {
                Ok(skate) => {
                    log::info("Skate 3 is preloaded: rides start at once.");
                    m.skate = Some(Box::new(skate));
                    m.greet = true;
                }
                Err(e) => log::warn(&format!("Preloading Skate 3 failed (a ride will try again): {e}")),
            }
        }
        Ok(m)
    }

    fn tick(&mut self) {
        let field = Field::now();
        let mut left_area = false;
        let mut hit = false;
        let mut knocked_out = false;
        for e in events::all() {
            match e {
                Event::AreaChanged { .. } => {
                    left_area = true;
                    self.mw2.area_changed();
                }
                Event::HitTaken { .. } => {
                    hit = true;
                    self.mw2.hit();
                }
                Event::PlayerKo => {
                    knocked_out = true;
                    self.mw2.died();
                }
                Event::EnemyDefeated { enemy } => self.mw2.enemy_defeated(enemy),
                Event::HitDealt { damage, enemy } => self.mw2.dealt(enemy, damage),
                _ => {}
            }
        }
        self.options = options::Skating::read();
        let mw2 = options::Mw2::read();
        if self.mw2.active() {
            if !mw2.enabled || mw2.pressed() || knocked_out {
                self.mw2.exit();
                say(self, "MW2 mode off.");
            } else if field.running() {
                self.mw2.tick(&mw2);
            } else if !field.loading() {
                self.mw2.hold(&mw2);
            }
        } else if field.running() && !self.mw2.ready() {
            // MW2's sounds and pictures go to the game before the first use.
            self.mw2.warm();
        } else if field.running()
            && matches!(self.state, State::Off)
            && ((mw2.enabled && mw2.pressed()) || self.test_mw2.is_some_and(|t| kh2mod::tick() >= t))
        {
            self.mw2.enter();
            // A test run enters once, on the first running tick from its tick.
            self.mw2.test = self.test_mw2.take().is_some();
            let (b, k) = (options::button_name(mw2.button), options::key_name(mw2.key));
            say(self, &format!("MW2 mode. WASD / left stick move, arrows / right stick look, RT or mouse fire, LT aim, X / R reload, {k} (or {b}) leaves."));
        }
        if self.mw2.active() {
            self.draw_notice();
            return;
        }
        let (button, key) = self.options.ride_names();
        if self.greet && field.running() && self.options.enabled {
            self.greet = false;
            self.notice = Some((format!("Skate 3 is ready: press {key} (or {button}) to ride."), 240));
        }
        let riding = matches!(self.state, State::Riding);
        let pressed = (self.options.ride_pressed() && (self.options.enabled || riding))
            || self.test_start == Some(kh2mod::tick());
        let pushing = self.test_start.is_some_and(|t| kh2mod::tick() > t);
        match std::mem::replace(&mut self.state, State::Off) {
            State::Off => {
                if field.running()
                    && let Some(skate) = self.skate.as_deref_mut()
                {
                    skate.board.warm(self.options.board.as_deref());
                }
                if pressed && field.running() {
                    if !self.prepared {
                        say(self, "Choose your Skate 3 disc image: hold Shift as the game starts, then Settings.");
                    } else if kh2mod::tick_budget(START_MS) {
                        self.state = State::Starting;
                        if self.skate.is_none() {
                            self.notice = Some(("Getting on the board...".into(), 30));
                        }
                    }
                }
            }
            State::Starting => match start(&mut self.skate, &self.options) {
                Ok(()) => {
                    control::lock(true);
                    // The Keyblade is the board, and the command menu has
                    // nothing to do while skating.
                    control::hide_weapon(true);
                    hud::hide(hud::COMMAND_MENU);
                    // The first step after getting on is the slow one (the
                    // skater's graphs and sounds warm up): take it now, in
                    // this tick's long budget, not in the next 20 ms tick.
                    let warm = match self.skate.as_deref_mut() {
                        Some(skate) => step(skate, &self.options, pushing),
                        None => Err("Skate 3 is not loaded".into()),
                    };
                    match warm {
                        Ok(()) => {
                            say(self, &format!("Skateboarding. Space pushes, WASD steers, arrows flick tricks, Tab session marker, {key} gets off."));
                            self.state = State::Riding;
                        }
                        Err(e) => {
                            stop();
                            self.skate = None;
                            say(self, &format!("The skateboard could not start: {e}"));
                        }
                    }
                }
                Err(e) => say(self, &format!("The skateboard could not start: {e}")),
            },
            State::Riding => {
                let Some(skate) = self.skate.as_deref_mut() else {
                    stop();
                    return;
                };
                if pressed || left_area || field.loading() || knocked_out {
                    stop();
                } else if !field.running() {
                    // A menu is open: the ride waits.
                    self.state = State::Riding;
                } else {
                    if pushing && kh2mod::tick() % 60 == 0 {
                        kh2mod::info!(
                            "test ride at {}: Sora {:?} yaw {:.2} state {:?} tricks {}",
                            kh2mod::tick(),
                            player::position(),
                            player::yaw(),
                            skate.sim.state(),
                            skate.sim.tricks()
                        );
                    }
                    if hit && self.options.bail_on_hit {
                        // An enemy's blow: the skater bails, as from a hard knock.
                        skate.sim.knock_down();
                    }
                    match step(skate, &self.options, pushing) {
                        Ok(()) => self.state = State::Riding,
                        Err(e) => {
                            stop();
                            // The sim stopped for good: load it again next ride.
                            self.skate = None;
                            say(self, &format!("The skateboard stopped: {e}"));
                        }
                    }
                }
            }
        }
        self.draw_notice();
    }

    fn stop(&mut self) {
        if matches!(self.state, State::Riding) {
            stop();
        }
        self.mw2.exit();
    }
}

impl SkateMod {
    fn draw_notice(&mut self) {
        if let Some((text, left)) = &mut self.notice {
            if self.mw2.active() {
                self.mw2.notice(640., 600., 17., Color::WHITE, text);
            } else {
                hud::text_with(640., 600., 22., Color::WHITE, 0.5, hud::Face::Bold, text);
            }
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.notice = None;
            }
        }
    }
}

/// Loads Skate 3: the skater (on a floor where he waits for a ride), the
/// sounds and the trick display.
fn load() -> Result<Skate, String> {
    let w = WAITING_FLOOR;
    let terrain = SimTerrain::Host {
        triangles: vec![
            [[-w, 0., -w], [-w, 0., w], [w, 0., w]],
            [[-w, 0., -w], [w, 0., w], [w, 0., -w]],
        ],
        spawn: [0., 0., 0.],
        heading: 0.,
    };
    let sim = Sim::load_with(Path::new(ROOT), terrain, Difficulty::default())?;
    let rest = rider_bones(&sim);
    let audio = match SkaterAudio::open(Path::new(ROOT)) {
        Ok(audio) => Some(audio),
        Err(e) => {
            log::warn(&format!("Skate 3's sounds could not load, rides are silent: {e}"));
            None
        }
    };
    let display = score::load(&Path::new(ROOT).join("private/hud"), &sim);
    Ok(Skate {
        sim,
        rest,
        rig: None,
        stream: audio.as_ref().map(SkaterAudio::stream),
        audio,
        display,
        pictures: None,
        session: marker::Session::default(),
        board: board::Board::default(),
    })
}

/// Puts the skater on the room's collision at Sora's place and facing
/// (loading Skate 3 first if the preload did not).
fn start(skate: &mut Option<Box<Skate>>, options: &options::Skating) -> Result<(), String> {
    let metres = |v: Vec3| (v / UNITS).to_array();
    let triangles: Vec<[[f32; 3]; 3]> = world::triangles()
        .into_iter()
        .map(|t| t.map(|p| metres(Vec3::from_array(p))))
        .collect();
    if triangles.is_empty() {
        return Err("this room has no collision".into());
    }
    if skate.is_none() {
        *skate = Some(Box::new(load()?));
    }
    let Some(skate) = skate.as_deref_mut() else {
        return Err("Skate 3 is not loaded".into());
    };
    skate.sim.relocate(&triangles, metres(Vec3::from_array(player::position())), player::yaw())?;
    skate.session.clear();
    skate.board.start(&skate.sim, options.board.as_deref());
    if skate.rig.is_none() {
        let bind: Vec<Mat4> = player::rest_bones().iter().map(Mat4::from_cols_array).collect();
        let rig = rig::Rig::new(bind, player::bone_parents());
        if rig.is_none() {
            log::warn("Sora's skeleton is not the one the bone map was made for: he rides in his own pose.");
        }
        skate.rig = Some(rig);
    }
    if let Some(display) = &mut skate.display
        && let Err(e) = display.reset(&skate.sim)
    {
        log::warn(&format!("Skate 3's trick display could not start over: {e}"));
        skate.display = None;
    }
    if let (Some(display), None) = (&skate.display, &skate.pictures) {
        match score::Pictures::upload(&Path::new(ROOT).join("private/hud"), display) {
            Ok(p) => skate.pictures = Some(p),
            Err(e) => {
                log::warn(&format!("Skate 3's trick display could not load: {e}"));
                skate.display = None;
            }
        }
    }
    Ok(())
}

/// Gets off: Sora, the camera and his pose go back to the game.
fn stop() {
    control::lock(false);
    control::hide_weapon(false);
    hud::hide(0);
    control::clear_pose();
    camera::release();
}

/// One 60 Hz step of the ride (or of the session marker menu, which holds
/// the ride still).
fn step(skate: &mut Skate, options: &options::Skating, test_push: bool) -> Result<(), String> {
    let [l, t, r, b] = hud::canvas();
    skate.sim.set_camera_aspect_ratio((r - l) / (b - t).max(1.));
    let ask = skate.session.input();
    if let Some(ask) = ask {
        skate.session.apply(ask, &mut skate.sim);
    }
    let paused = skate.session.menu_open();
    if !paused {
        let mut pad = read_pad();
        if test_push {
            // Push every other half second and lean right a little; every
            // three seconds, an ollie (right stick down, then up).
            let phase = kh2mod::tick() % 180;
            if phase < 110 && (kh2mod::tick() / 30) % 2 == 0 {
                pad.buttons |= 0x1000;
            }
            pad.left = [6000, 20000];
            if (120..130).contains(&phase) {
                pad.right = [0, -32767];
            } else if (130..136).contains(&phase) {
                pad.right = [0, 32767];
            }
        }
        skate.sim.tick(Some(pad), true)?;
        if let (Some(audio), Some(stream)) = (&mut skate.audio, &mut skate.stream) {
            audio.tick(&skate.sim);
            play(stream, options.volume);
        }
        if options.trick_hits {
            skate.board.strike(&skate.sim);
        }
    }
    skate.board.draw(&skate.sim);
    if let (Some(display), Some(pictures), true) =
        (&mut skate.display, &skate.pictures, options.trick_display)
    {
        if paused {
            score::show(display, pictures);
        } else {
            score::step(display, &skate.sim, pictures);
        }
    }
    let root = skate.sim.skater_root();
    let at = root.translation * UNITS;
    let forward = root.rotation * Vec3::Z;
    let yaw = forward.x.atan2(forward.z);
    control::set_position(at.to_array());
    control::set_yaw(yaw);
    // The rider's pose on Sora, in his root's space (his root turns by yaw
    // only; the rider's pitch and roll go into the bones).
    if let Some(Some(rig)) = &skate.rig {
        let bones = rider_bones(&skate.sim);
        if let Some(pose) = rig.pose(&bones, &skate.rest) {
            let lean = Mat4::from_quat(Quat::from_rotation_y(-yaw) * root.rotation);
            let pose: Vec<[f32; 16]> = pose.iter().map(|m| (lean * *m).to_cols_array()).collect();
            control::set_pose(&pose);
        }
    }
    if let Some((mut view, fov)) = skate.sim.camera() {
        view.translation *= UNITS;
        camera::set_matrix(&view.to_matrix().to_cols_array(), fov);
    }
    skate.session.draw();
    let (_, key) = options.ride_names();
    hud::text(
        40.,
        680.,
        18.,
        Color(255, 255, 255, 200),
        &format!("Skate 3: Space push, WASD steer, arrows flick, Tab session marker, {key} get off"),
    );
    Ok(())
}

/// Tops the mod's stream up to [`SOUND_AHEAD`] frames of the skater's
/// sounds (about one tick's worth at 60 ticks a second; more after a slow
/// tick, none while enough is waiting).
fn play(stream: &mut SkaterStream, volume: f32) {
    let frames = SOUND_AHEAD.saturating_sub(sound::stream_queued());
    if frames == 0 {
        return;
    }
    let mut samples = vec![0f32; frames * 2];
    stream.fill(&mut samples);
    if volume < 1. {
        samples.iter_mut().for_each(|s| *s *= volume);
    }
    sound::stream_push(samples.as_chunks::<2>().0);
}

/// The rider's model-space bones with translations in field units.
fn rider_bones(sim: &Sim) -> Vec<Mat4> {
    sim.pose()
        .iter()
        .map(|b| {
            let mut m = b.model;
            m.w_axis = (m.w_axis.truncate() * UNITS).extend(1.);
            m
        })
        .collect()
}

/// Keyboard and pad as an Xbox 360 pad. Keyboard: WASD the left stick,
/// arrows the right stick (flicks), Space A (push), Left Shift B, F X, R Y,
/// Z / C the bumpers, Q / E the triggers.
fn read_pad() -> XboxState {
    use kh2mod::input::{axis, button_down, key_down};
    let mut s = XboxState::default();
    let keys = |neg: Key, pos: Key| ((key_down(pos) as i32 - key_down(neg) as i32) * i16::MAX as i32) as i16;
    let stick = |a: Axis| (axis(a).clamp(-1., 1.) * i16::MAX as f32) as i16;
    let merge = |k: i16, p: i16| if k != 0 { k } else { p };
    s.left = [
        merge(keys(Key::A, Key::D), stick(Axis::LeftX)),
        merge(keys(Key::S, Key::W), stick(Axis::LeftY)),
    ];
    s.right = [
        merge(keys(Key::Left, Key::Right), stick(Axis::RightX)),
        merge(keys(Key::Down, Key::Up), stick(Axis::RightY)),
    ];
    for (key, bit) in [
        (Key::Space, 0x1000),
        (Key::ShiftLeft, 0x2000),
        (Key::F, 0x4000),
        (Key::R, 0x8000),
        (Key::Z, 0x0100),
        (Key::C, 0x0200),
    ] {
        if key_down(key) {
            s.buttons |= bit;
        }
    }
    for (button, bit) in [
        (Button::Up, 0x0001),
        (Button::Down, 0x0002),
        (Button::Left, 0x0004),
        (Button::Right, 0x0008),
        (Button::Start, 0x0010),
        (Button::R3, 0x0080),
        (Button::L1, 0x0100),
        (Button::R1, 0x0200),
        (Button::South, 0x1000),
        (Button::East, 0x2000),
        (Button::West, 0x4000),
        (Button::North, 0x8000),
    ] {
        if button_down(button) {
            s.buttons |= bit;
        }
    }
    let trigger = |k: Key, a: Axis| if key_down(k) { 255 } else { (axis(a).clamp(0., 1.) * 255.) as u8 };
    s.triggers = [trigger(Key::Q, Axis::L2), trigger(Key::E, Axis::R2)];
    s
}

export_mod!(SkateMod);
