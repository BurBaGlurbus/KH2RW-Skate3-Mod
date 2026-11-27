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

mod disc;
mod rig;
mod score;

use bevy::math::{Mat4, Quat, Vec3};
use kh2mod::input::{Axis, Binding, Button, Key};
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
/// The one long tick a ride's start takes (building the skater).
const START_MS: u32 = 4000;
/// Sound kept waiting on the stream (frames at 48 kHz): 50 ms.
const SOUND_AHEAD: usize = 2400;

enum State {
    Off,
    /// The ride starts next tick (the long one).
    Starting,
    Riding(Box<Ride>),
}

struct Ride {
    sim: Sim,
    rest: Vec<Mat4>,
    rig: Option<rig::Rig>,
    /// The skater's sounds (None: silent).
    stream: Option<SkaterStream>,
    /// Skate 3's trick and score display (None: not shown).
    display: Option<ScoreHud>,
}

struct SkateMod {
    ride: Binding,
    /// Test runs only: a cache file `test-ride.txt` with the tick to get on
    /// (and push from then on), for unattended checks without a keyboard.
    test_start: Option<u64>,
    state: State,
    prepared: bool,
    /// Skate 3's sounds, decoded once (None: silent rides).
    audio: Option<SkaterAudio>,
    /// The trick display's pictures, uploaded on the first ride.
    pictures: Option<score::Pictures>,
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
        let ride = Binding::new("Ride a skateboard", Some(Key::J), Some(Button::L3))
            .ok_or("no binding left")?;
        let test_start = kh2mod::cache::read("test-ride.txt")
            .ok()
            .and_then(|b| String::from_utf8_lossy(&b).trim().parse().ok());
        let mut m = SkateMod {
            ride,
            test_start,
            state: State::Off,
            prepared: false,
            audio: None,
            pictures: None,
            notice: None,
        };
        match disc::prepare(Path::new(ROOT)) {
            Ok(()) => m.prepared = true,
            Err(e) => say(&mut m, &e),
        }
        if m.prepared {
            // Here rather than at a ride's start: it reads the sounds from
            // the cache, which can take seconds the first time.
            match SkaterAudio::open(Path::new(ROOT)) {
                Ok(audio) => m.audio = Some(audio),
                Err(e) => log::warn(&format!("Skate 3's sounds could not load, rides are silent: {e}")),
            }
        }
        Ok(m)
    }

    fn tick(&mut self) {
        let field = Field::now();
        let mut left_area = false;
        for e in events::all() {
            if matches!(e, Event::AreaChanged { .. }) {
                left_area = true;
            }
        }
        let pressed = self.ride.pressed() || self.test_start == Some(kh2mod::tick());
        let pushing = self.test_start.is_some_and(|t| kh2mod::tick() > t);
        match std::mem::replace(&mut self.state, State::Off) {
            State::Off => {
                if pressed && field.running() {
                    if !self.prepared {
                        say(self, "Choose your Skate 3 disc image on the Mods screen (Right), then restart.");
                    } else if kh2mod::tick_budget(START_MS) {
                        self.state = State::Starting;
                        self.notice = Some(("Getting on the board...".into(), 30));
                    }
                }
            }
            State::Starting => match start(self.audio.as_mut(), &mut self.pictures) {
                Ok(ride) => {
                    control::lock(true);
                    say(self, "Skateboarding. Space pushes, WASD steers, arrows flick tricks, J gets off.");
                    self.state = State::Riding(Box::new(ride));
                }
                Err(e) => say(self, &format!("The skateboard could not start: {e}")),
            },
            State::Riding(mut ride) => {
                if pressed || left_area || field.loading() {
                    stop();
                } else if !field.running() {
                    // A menu is open: the ride waits.
                    self.state = State::Riding(ride);
                } else {
                    if pushing && kh2mod::tick() % 60 == 0 {
                        kh2mod::info!(
                            "test ride at {}: Sora {:?} yaw {:.2} state {:?}",
                            kh2mod::tick(),
                            player::position(),
                            player::yaw(),
                            ride.sim.state()
                        );
                    }
                    match step(&mut ride, self.audio.as_mut(), self.pictures.as_ref(), pushing) {
                        Ok(()) => self.state = State::Riding(ride),
                        Err(e) => {
                            stop();
                            say(self, &format!("The skateboard stopped: {e}"));
                        }
                    }
                }
            }
        }
        if let Some((text, left)) = &mut self.notice {
            hud::text_with(640., 640., 22., Color::WHITE, 0.5, hud::Face::Bold, text);
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.notice = None;
            }
        }
    }

    fn stop(&mut self) {
        if matches!(self.state, State::Riding(_)) {
            stop();
        }
    }
}

/// Builds the skater on the room's collision at Sora's place and facing,
/// with Skate 3's sounds and trick display.
fn start(audio: Option<&mut SkaterAudio>, pictures: &mut Option<score::Pictures>) -> Result<Ride, String> {
    let metres = |v: Vec3| (v / UNITS).to_array();
    let triangles: Vec<[[f32; 3]; 3]> = world::triangles()
        .into_iter()
        .map(|t| t.map(|p| metres(Vec3::from_array(p))))
        .collect();
    if triangles.is_empty() {
        return Err("this room has no collision".into());
    }
    let terrain = SimTerrain::Host {
        triangles,
        spawn: metres(Vec3::from_array(player::position())),
        heading: player::yaw(),
    };
    let sim = Sim::load_with(Path::new(ROOT), terrain, Difficulty::default())?;
    let rest = rider_bones(&sim);
    let bind: Vec<Mat4> = player::rest_bones().iter().map(Mat4::from_cols_array).collect();
    let rig = rig::Rig::new(bind, player::bone_parents());
    if rig.is_none() {
        log::warn("Sora's skeleton is not the one the bone map was made for: he rides in his own pose.");
    }
    let stream = audio.and_then(|audio| match audio.restart() {
        Ok(()) => Some(audio.stream()),
        Err(e) => {
            log::warn(&format!("Skate 3's sounds could not start, this ride is silent: {e}"));
            None
        }
    });
    let display = score::start(&Path::new(ROOT).join("private/hud"), &sim, pictures);
    Ok(Ride {
        sim,
        rest,
        rig,
        stream,
        display,
    })
}

/// Gets off: Sora, the camera and his pose go back to the game.
fn stop() {
    control::lock(false);
    control::clear_pose();
    camera::release();
}

/// One 60 Hz step of the ride.
fn step(
    ride: &mut Ride,
    audio: Option<&mut SkaterAudio>,
    pictures: Option<&score::Pictures>,
    test_push: bool,
) -> Result<(), String> {
    let [l, t, r, b] = hud::canvas();
    ride.sim.set_camera_aspect_ratio((r - l) / (b - t).max(1.));
    let mut pad = read_pad();
    if test_push {
        // Push every other half second and lean right a little.
        if (kh2mod::tick() / 30) % 2 == 0 {
            pad.buttons |= 0x1000;
        }
        pad.left = [6000, 20000];
    }
    ride.sim.tick(Some(pad), true)?;
    if let (Some(audio), Some(stream)) = (audio, &mut ride.stream) {
        audio.tick(&ride.sim);
        play(stream);
    }
    if let (Some(display), Some(pictures)) = (&mut ride.display, pictures) {
        score::step(display, &ride.sim, pictures);
    }
    let root = ride.sim.skater_root();
    let at = root.translation * UNITS;
    let forward = root.rotation * Vec3::Z;
    let yaw = forward.x.atan2(forward.z);
    control::set_position(at.to_array());
    control::set_yaw(yaw);
    // The rider's pose on Sora, in his root's space (his root turns by yaw
    // only; the rider's pitch and roll go into the bones).
    if let Some(rig) = &ride.rig {
        let bones = rider_bones(&ride.sim);
        if let Some(pose) = rig.pose(&bones, &ride.rest) {
            let lean = Mat4::from_quat(Quat::from_rotation_y(-yaw) * root.rotation);
            let pose: Vec<[f32; 16]> = pose.iter().map(|m| (lean * *m).to_cols_array()).collect();
            control::set_pose(&pose);
        }
    }
    if let Some((mut view, fov)) = ride.sim.camera() {
        view.translation *= UNITS;
        camera::set_matrix(&view.to_matrix().to_cols_array(), fov);
    }
    hud::text(40., 680., 18., Color(255, 255, 255, 200), "Skate 3: Space push, WASD steer, arrows flick, J get off");
    Ok(())
}

/// Tops the mod's stream up to [`SOUND_AHEAD`] frames of the skater's
/// sounds (about one tick's worth at 60 ticks a second; more after a slow
/// tick, none while enough is waiting).
fn play(stream: &mut SkaterStream) {
    let frames = SOUND_AHEAD.saturating_sub(sound::stream_queued());
    if frames == 0 {
        return;
    }
    let mut samples = vec![0f32; frames * 2];
    stream.fill(&mut samples);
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
        (Button::Select, 0x0020),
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
