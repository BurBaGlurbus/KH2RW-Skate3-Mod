//! MW2 mode, the part that needs no MW2 files: Sora seen from his own eyes,
//! moving and aiming as in Modern Warfare 2, shooting the room's Heartless,
//! kill streaks with their points, and a minimap that shows him and the
//! Heartless (red) in the KH2 room. No MW2 map is ever loaded.
//!
//! MW2's own sounds, HUD art, gun and hand models and animations come from
//! the player's own installed copy, in a later version; until then the HUD
//! is drawn plainly and the mode is silent.

use bevy::math::{Mat4, Quat, Vec2, Vec3};
use kh2mod::input::{
    self, Axis, Button, Key, axis, button_down, button_pressed, key_down, key_pressed,
};
use kh2mod::{Color, attack, camera, control, enemies, hud, player, world};

use crate::options;

/// Eye height above Sora's feet (field units; he is about 171 tall).
const EYE: f32 = 150.;
/// MW2's run speed, 190 inches a second, in field units a tick.
const RUN: f32 = 190. * 2.54 / 60.;
const SPRINT: f32 = 1.5;
const ADS_SPEED: f32 = 0.5;
/// Gravity and the jump's start speed (units a tick): a 39 inch jump.
const GRAVITY: f32 = 800. * 2.54 / 3600.;
const JUMP: f32 = 10.6;
/// The body's radius for walls, and the highest step walked up.
const RADIUS: f32 = 30.;
const STEP: f32 = 45.;
/// The rifle (an M4A1's numbers): 750 rounds a minute, 30 a magazine.
const FIRE_TICKS: u32 = 5;
const MAGAZINE: u32 = 30;
const RESERVE: u32 = 120;
const RELOAD_TICKS: u32 = 130;
const RANGE: f32 = 8000.;
/// Hip-fire spread (radians) and recoil kick a shot.
const HIP_SPREAD: f32 = 0.06;
const RECOIL: f32 = 0.012;
/// How much of a shot's kick stays (the muzzle climbs a little, as an
/// M4A1's does); the rest settles back within a few ticks.
const CLIMB: f32 = 0.0015;
const SETTLE: f32 = 0.8;
/// A Heartless that falls within this many ticks of Sora's hit is his kill.
const CREDIT_TICKS: u64 = 240;
/// A Heartless as a target: an upright cylinder from its position.
const TARGET_RADIUS: f32 = 55.;
const TARGET_HEIGHT: f32 = 170.;
/// Points: MW2's kill and its streak rewards.
const KILL_POINTS: u32 = 100;
/// The minimap: its square on the HUD and what it covers (field units).
const MAP_X: f32 = 30.;
const MAP_Y: f32 = 30.;
const MAP_SIZE: f32 = 220.;
const MAP_RANGE: f32 = 2000.;
const UAV_TICKS: u32 = 30 * 60;
/// A Predator Missile's blast: its reach and how many ticks it strikes.
const BLAST_RADIUS: f32 = 400.;
const BLAST_TICKS: u32 = 40;
/// Attack keys: each shot its own, so every shot can hit.
const KEY_BASE: u32 = 0x4d57_0000;
/// The game's ATKP rows the attacks use (00battle `atkp`, sub-table 0;
/// their damage comes from Sora's strength). A rifle round: row 196,
/// power 100 (as the Keyblade's first combo hit, the attack API's default),
/// a flinch with no knockback, so a stream of rounds holds a Heartless in
/// place instead of pushing or juggling it: a Shadow falls to 4. The
/// Predator's blast: row 1910, power 250, a blow that throws enemies up,
/// struck each tick of the blast.
const RIFLE_ROW: u16 = 196;
const BLAST_ROW: u16 = 1910;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Streak {
    Uav,
    CarePackage,
    Predator,
}

impl Streak {
    const ALL: [(u32, Streak); 3] = [
        (3, Streak::Uav),
        (5, Streak::CarePackage),
        (7, Streak::Predator),
    ];

    fn name(self) -> &'static str {
        match self {
            Streak::Uav => "UAV",
            Streak::CarePackage => "Care Package",
            Streak::Predator => "Predator Missile",
        }
    }
}

/// A line that floats up and fades (points, call-outs).
struct Popup {
    text: String,
    color: Color,
    left: u32,
    y: f32,
}

pub struct Mw2 {
    active: bool,
    position: Vec3,
    vertical: f32,
    grounded: bool,
    yaw: f32,
    pitch: f32,
    ads: bool,
    ads_blend: f32,
    magazine: u32,
    reserve: u32,
    cooldown: u32,
    reloading: u32,
    shots: u32,
    hit_marker: u32,
    /// The view's recoil offset over `pitch` (settles to 0).
    kick: f32,
    rng: u64,
    /// Heartless Sora's shots hit, with the tick of the last hit.
    hits: Vec<(u32, u64)>,
    /// Points this session, kills since the last KO, and the earned streak
    /// rewards waiting to be used (oldest first).
    score: u32,
    streak: u32,
    rewards: Vec<Streak>,
    uav: u32,
    /// A Predator Missile on its way: where, and ticks to impact.
    predator: Option<(Vec3, u32)>,
    /// A landed Predator's blast: where, and ticks it still strikes.
    blast: Option<(Vec3, u32)>,
    popups: Vec<Popup>,
    /// The area's floors for the minimap (top view), read once an area.
    floors: Vec<[Vec2; 3]>,
    resync: bool,
}

impl Default for Mw2 {
    fn default() -> Mw2 {
        Mw2 {
            active: false,
            position: Vec3::ZERO,
            vertical: 0.,
            grounded: true,
            yaw: 0.,
            pitch: 0.,
            ads: false,
            ads_blend: 0.,
            magazine: MAGAZINE,
            reserve: RESERVE,
            cooldown: 0,
            reloading: 0,
            shots: 0,
            hit_marker: 0,
            kick: 0.,
            rng: kh2mod::random_seed() | 1,
            hits: Vec::new(),
            score: 0,
            streak: 0,
            rewards: Vec::new(),
            uav: 0,
            predator: None,
            blast: None,
            popups: Vec::new(),
            floors: Vec::new(),
            resync: false,
        }
    }
}

/// Facing as the game measures it: forward is (sin yaw, 0, cos yaw).
fn forward_of(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    )
}

/// MW2's field of view (horizontal at 4:3, as cg_fov) as a vertical one.
fn vertical_fov(degrees: f32) -> f32 {
    2. * ((degrees.to_radians() / 2.).tan() * 0.75).atan()
}

impl Mw2 {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn enter(&mut self) {
        self.active = true;
        self.position = Vec3::from_array(player::position());
        self.yaw = player::yaw();
        self.pitch = 0.;
        self.vertical = 0.;
        self.grounded = true;
        self.ads = false;
        self.reloading = 0;
        self.floors = read_floors();
        control::lock(true);
        hud::hide(hud::ALL);
        input::capture_mouse(true);
        self.say("MW2 mode", Color(140, 220, 120, 255));
    }

    pub fn exit(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        self.predator = None;
        self.blast = None;
        control::lock(false);
        control::clear_pose();
        camera::release();
        hud::hide(0);
        input::capture_mouse(false);
    }

    /// Sora moved to another area (or the game put him somewhere): pick up
    /// his place and the new room's floors on the next running tick.
    pub fn area_changed(&mut self) {
        self.resync = true;
    }

    /// An enemy lost HP: at 0 it is a kill even when the game reuses its
    /// slot for the next Heartless before it is ever seen defeated.
    pub fn dealt(&mut self, enemy: u32, damage: i32) {
        if !self.active {
            return;
        }
        let hp = enemies::all().into_iter().find(|e| e.id == enemy).map(|e| e.hp);
        if hp.is_some_and(|hp| hp <= 0) {
            self.enemy_defeated(enemy);
        }
    }

    /// Sora was knocked out: the streak is lost, as on dying in MW2.
    pub fn died(&mut self) {
        self.streak = 0;
    }

    /// An enemy fell: a kill of Sora's when his shots hit it lately (the
    /// party's kills earn nothing, as a teammate's kill in MW2).
    pub fn enemy_defeated(&mut self, enemy: u32) {
        if !self.active {
            return;
        }
        let now = kh2mod::tick();
        self.hits.retain(|&(_, t)| now.saturating_sub(t) <= CREDIT_TICKS);
        let Some(i) = self.hits.iter().position(|&(id, _)| id == enemy) else {
            return;
        };
        self.hits.remove(i);
        self.score += KILL_POINTS;
        self.streak += 1;
        // Scavenger: a kill gives back a magazine.
        self.reserve = (self.reserve + MAGAZINE).min(RESERVE * 2);
        self.popup(format!("+{KILL_POINTS}"), Color(255, 230, 90, 255));
        for (kills, reward) in Streak::ALL {
            if self.streak == kills {
                self.rewards.push(reward);
                self.say(
                    &format!("{} ready", reward.name()),
                    Color(255, 255, 255, 255),
                );
            }
        }
    }

    fn say(&mut self, text: &str, color: Color) {
        self.popups.push(Popup {
            text: text.to_owned(),
            color,
            left: 150,
            y: 300.,
        });
    }

    fn popup(&mut self, text: String, color: Color) {
        self.popups.push(Popup {
            text,
            color,
            left: 60,
            y: 390.,
        });
    }

    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32 * 2. - 1.
    }

    /// One tick of MW2 mode while the field runs.
    pub fn tick(&mut self, o: &options::Mw2) {
        if self.resync {
            self.resync = false;
            self.position = Vec3::from_array(player::position());
            self.vertical = 0.;
            self.floors = read_floors();
            self.predator = None;
        }
        self.look(o);
        self.walk();
        self.shoot(o);
        self.use_streak();
        self.view(o);
        self.hide_sora();
        if o.hud {
            self.draw_hud(o);
        }
    }

    /// While a menu is open: hold the view, draw nothing new.
    pub fn hold(&mut self, o: &options::Mw2) {
        self.view(o);
        self.hide_sora();
    }

    fn look(&mut self, o: &options::Mw2) {
        let keys = |neg: Key, pos: Key| key_down(pos) as i32 as f32 - key_down(neg) as i32 as f32;
        let x = axis(Axis::RightX) + keys(Key::Left, Key::Right);
        let mut y = axis(Axis::RightY) + keys(Key::Down, Key::Up);
        if o.invert {
            y = -y;
        }
        let ads = if self.ads { 0.5 } else { 1. };
        let speed = o.sensitivity as f32 * 0.008 * ads;
        // The mouse (window pixels a tick) turns the view too.
        let (mx, my) = input::mouse_delta();
        let my = if o.invert { -my } else { my };
        let mouse = o.sensitivity as f32 * 0.0007 * ads;
        self.yaw -= x.clamp(-1., 1.) * speed + mx * mouse;
        self.pitch = (self.pitch + y.clamp(-1., 1.) * speed - my * mouse).clamp(-1.4, 1.4);
        self.kick *= SETTLE;
        let trigger = axis(Axis::L2) > 0.5 || key_down(Key::MouseRight);
        if o.hold_to_aim {
            self.ads = trigger && self.reloading == 0;
        } else if button_pressed(Button::L2) || key_pressed(Key::MouseRight) {
            self.ads = !self.ads;
        }
        if self.reloading > 0 {
            self.ads = false;
        }
        let target = if self.ads { 1. } else { 0. };
        self.ads_blend += (target - self.ads_blend) * 0.3;
    }

    fn walk(&mut self) {
        let keys = |neg: Key, pos: Key| key_down(pos) as i32 as f32 - key_down(neg) as i32 as f32;
        let side = (axis(Axis::LeftX) + keys(Key::A, Key::D)).clamp(-1., 1.);
        let ahead = (axis(Axis::LeftY) + keys(Key::S, Key::W)).clamp(-1., 1.);
        let forward = Vec3::new(self.yaw.sin(), 0., self.yaw.cos());
        let right = Vec3::new(-forward.z, 0., forward.x);
        let mut wish = forward * ahead + right * side;
        if wish.length() > 1. {
            wish = wish.normalize();
        }
        let sprint =
            (button_down(Button::L3) || key_down(Key::ShiftLeft)) && ahead > 0.5 && !self.ads;
        let speed = RUN
            * if sprint {
                SPRINT
            } else if self.ads {
                ADS_SPEED
            } else {
                1.
            };
        let mut step = wish * speed;
        // Walls: slide along what the step would run into, at knee and
        // chest height.
        for height in [STEP + 5., 120.] {
            if step.length_squared() < 1e-6 {
                break;
            }
            let from = self.position + Vec3::Y * height;
            let reach = step + step.normalize() * RADIUS;
            if let Some(hit) = world::raycast(from.to_array(), (from + reach).to_array()) {
                let n = Vec3::from_array(hit.normal).with_y(0.).normalize_or_zero();
                step -= n * step.dot(n).min(0.);
                let gap = (hit.t * reach.length() - RADIUS).max(0.);
                if step.dot(-n) > 0. {
                    step = step.normalize() * gap.min(step.length());
                }
            }
        }
        let jump = button_pressed(Button::South) || key_pressed(Key::Space);
        if self.grounded && jump {
            self.vertical = JUMP;
            self.grounded = false;
        }
        self.vertical -= GRAVITY;
        let mut next = self.position + step + Vec3::Y * self.vertical;
        // The floor under the next place: stand on it when within a step
        // above, or when falling onto it.
        let top = next + Vec3::Y * STEP;
        let bottom = next - Vec3::Y * (STEP + self.vertical.abs());
        match world::raycast(top.to_array(), bottom.to_array()) {
            Some(hit) if self.vertical <= 0. => {
                next.y = hit.point[1];
                self.vertical = 0.;
                self.grounded = true;
            }
            _ => self.grounded = false,
        }
        // Never fall out of the room: a long way down, back to the start.
        if next.y < self.position.y - 3000. {
            next = Vec3::from_array(player::position());
        }
        self.position = next;
        control::set_position(next.to_array());
        control::set_yaw(self.yaw);
    }

    fn eye(&self) -> Vec3 {
        self.position + Vec3::Y * EYE
    }

    fn shoot(&mut self, o: &options::Mw2) {
        self.cooldown = self.cooldown.saturating_sub(1);
        self.hit_marker = self.hit_marker.saturating_sub(1);
        if self.reloading > 0 {
            self.reloading -= 1;
            if self.reloading == 0 {
                let take = (MAGAZINE - self.magazine).min(self.reserve);
                self.magazine += take;
                self.reserve -= take;
            }
            return;
        }
        let reload = button_pressed(Button::West) || key_pressed(Key::R);
        if (reload || self.magazine == 0) && self.magazine < MAGAZINE && self.reserve > 0 {
            self.reloading = RELOAD_TICKS;
            return;
        }
        let fire = axis(Axis::R2) > 0.5 || key_down(Key::MouseLeft) || button_down(Button::R1);
        if !fire || self.cooldown > 0 || self.magazine == 0 {
            return;
        }
        self.cooldown = FIRE_TICKS;
        self.magazine -= 1;
        self.shots = self.shots.wrapping_add(1);
        let kick = RECOIL * (1. - 0.5 * self.ads_blend);
        self.kick = (self.kick + kick).min(0.08);
        self.pitch = (self.pitch + CLIMB * (1. - 0.5 * self.ads_blend)).min(1.4);
        let spread = HIP_SPREAD * (1. - self.ads_blend);
        let yaw = self.yaw + self.random() * spread;
        let pitch = self.pitch + self.kick + self.random() * spread;
        let from = self.eye();
        let dir = forward_of(yaw, pitch);
        let mut far = RANGE;
        if let Some(hit) = world::raycast(from.to_array(), (from + dir * RANGE).to_array()) {
            far = hit.t * RANGE;
        }
        let mut best: Option<(f32, Vec3, u32)> = None;
        for e in enemies::all().into_iter().filter(|e| e.alive) {
            let base = Vec3::from_array(e.position);
            if let Some(t) = ray_cylinder(from, dir, base, TARGET_RADIUS, TARGET_HEIGHT)
                && t < far
                && best.is_none_or(|(b, _, _)| t < b)
            {
                best = Some((t, base + Vec3::Y * (TARGET_HEIGHT * 0.5), e.id));
            }
        }
        if let Some((_, centre, id)) = best {
            let key = KEY_BASE + (self.shots & 0xffff);
            if attack::sphere(key, RIFLE_ROW, centre.to_array(), TARGET_RADIUS).is_ok() {
                let now = kh2mod::tick();
                match self.hits.iter_mut().find(|h| h.0 == id) {
                    Some(h) => h.1 = now,
                    None => self.hits.push((id, now)),
                }
                if o.hit_markers {
                    self.hit_marker = 12;
                }
            }
        }
    }

    /// D-pad Right (or 5) uses the oldest earned streak reward (not 4: the
    /// game's Start key on PC).
    fn use_streak(&mut self) {
        if let Some((at, left)) = &mut self.predator {
            *left -= 1;
            if *left == 0 {
                let at = *at;
                self.predator = None;
                self.blast = Some((at, BLAST_TICKS));
                self.say("Predator Missile hit", Color(255, 120, 80, 255));
            }
        }
        // The blast: one attack a tick (each its own, so each can hurt) for
        // a moment, so it is a missile's damage and not a single rifle
        // round's; whatever it catches is Sora's kill.
        if let Some((at, left)) = self.blast {
            let left = left - 1;
            self.blast = (left > 0).then_some((at, left));
            let key = KEY_BASE + 0xf000 + (left & 0xff);
            let _ = attack::sphere(key, BLAST_ROW, at.to_array(), BLAST_RADIUS);
            let now = kh2mod::tick();
            for e in enemies::all().into_iter().filter(|e| e.alive) {
                if Vec3::from_array(e.position).distance(at) <= BLAST_RADIUS + 50. {
                    self.hits.retain(|h| h.0 != e.id);
                    self.hits.push((e.id, now));
                }
            }
        }
        self.uav = self.uav.saturating_sub(1);
        if !(button_pressed(Button::Right) || key_pressed(Key::Digit5)) || self.rewards.is_empty() {
            return;
        }
        let reward = self.rewards.remove(0);
        match reward {
            Streak::Uav => {
                self.uav = UAV_TICKS;
                self.say("UAV online", Color(140, 220, 120, 255));
            }
            Streak::CarePackage => {
                // Stand-in until the crate can be drawn: its usual gifts at once.
                self.magazine = MAGAZINE;
                self.reserve = RESERVE * 2;
                control::set_hp(player::max_hp());
                self.say("Care Package: ammo and health", Color(140, 220, 120, 255));
            }
            Streak::Predator => {
                let from = self.eye();
                let dir = forward_of(self.yaw, self.pitch);
                // It lands on the first thing along the view: a Heartless,
                // else the room (floor or wall).
                let far = world::raycast(from.to_array(), (from + dir * RANGE).to_array())
                    .map_or(RANGE, |h| h.t * RANGE);
                let mut at = from + dir * if far < RANGE { far } else { 1500. };
                let mut nearest = far;
                for e in enemies::all().into_iter().filter(|e| e.alive) {
                    let base = Vec3::from_array(e.position);
                    if let Some(t) = ray_cylinder(from, dir, base, TARGET_RADIUS, TARGET_HEIGHT)
                        && t < nearest
                    {
                        nearest = t;
                        at = base;
                    }
                }
                self.predator = Some((at, 90));
                self.say("Predator Missile inbound", Color(255, 120, 80, 255));
            }
        }
    }

    fn view(&self, o: &options::Mw2) {
        let rotation = Quat::from_rotation_y(self.yaw + std::f32::consts::PI)
            * Quat::from_rotation_x((self.pitch + self.kick).min(1.45));
        let m = Mat4::from_rotation_translation(rotation, self.eye());
        let fov = vertical_fov(o.fov as f32) * (1. - 0.3 * self.ads_blend);
        camera::set_matrix(&m.to_cols_array(), fov);
    }

    /// Sora's own body is not drawn in first person (MW2's hands come with
    /// the MW2 files): every bone shrunk to a point at his root.
    fn hide_sora(&self) {
        let n = player::bone_count();
        if n == 0 {
            return;
        }
        let tiny = Mat4::from_scale(Vec3::splat(1e-4)).to_cols_array();
        control::set_pose(&vec![tiny; n]);
    }

    fn draw_hud(&mut self, o: &options::Mw2) {
        let white = Color(255, 255, 255, 230);
        // Crosshair: four ticks that spread with movement, gone when aiming.
        if self.ads_blend < 0.5 {
            let gap = 10. + 30. * HIP_SPREAD * (1. - self.ads_blend) * 10. * 0.3 + self.kick * 300.;
            let (cx, cy) = (640., 360.);
            hud::rect(cx - gap - 12., cy - 1., 12., 2., white);
            hud::rect(cx + gap, cy - 1., 12., 2., white);
            hud::rect(cx - 1., cy - gap - 12., 2., 12., white);
            hud::rect(cx - 1., cy + gap, 2., 12., white);
        } else {
            hud::rect(639., 359., 2., 2., Color(255, 60, 60, 230));
        }
        if self.hit_marker > 0 && o.hit_markers {
            let a = (self.hit_marker * 20).min(255) as u8;
            for (dx, dy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                let (x0, y0) = (640. + dx * 6., 360. + dy * 6.);
                let (x1, y1) = (640. + dx * 14., 360. + dy * 14.);
                line(x0, y0, x1, y1, 2., Color(255, 255, 255, a));
            }
        }
        // Ammo and weapon, bottom right.
        hud::rect(1040., 640., 210., 56., Color(0, 0, 0, 120));
        hud::text_with(
            1236.,
            646.,
            30.,
            white,
            1.,
            hud::Face::Bold,
            &format!("{} / {}", self.magazine, self.reserve),
        );
        hud::text_with(
            1236.,
            678.,
            14.,
            Color(255, 255, 255, 170),
            1.,
            hud::Face::Body,
            "M4A1",
        );
        if self.reloading > 0 {
            hud::text_with(640., 420., 20., white, 0.5, hud::Face::Bold, "Reloading...");
        } else if self.magazine == 0 && self.reserve == 0 {
            hud::text_with(
                640.,
                420.,
                20.,
                Color(255, 90, 90, 255),
                0.5,
                hud::Face::Bold,
                "No ammo",
            );
        } else if self.magazine < MAGAZINE / 4 {
            hud::text_with(
                640.,
                420.,
                18.,
                Color(255, 220, 90, 255),
                0.5,
                hud::Face::Bold,
                "Press X / R to reload",
            );
        }
        // Score and streak, bottom left.
        hud::rect(30., 640., 260., 56., Color(0, 0, 0, 120));
        hud::text_with(
            44.,
            646.,
            22.,
            white,
            0.,
            hud::Face::Bold,
            &format!("{}", self.score),
        );
        hud::text_with(
            44.,
            674.,
            14.,
            Color(255, 255, 255, 170),
            0.,
            hud::Face::Body,
            &format!("Kill streak {}", self.streak),
        );
        for (i, (kills, reward)) in Streak::ALL.iter().enumerate() {
            let x = 180. + i as f32 * 34.;
            let earned = self.streak >= *kills;
            let waiting = self.rewards.contains(reward);
            let color = match (waiting, earned) {
                (true, _) => Color(140, 220, 120, 255),
                (false, true) => Color(255, 255, 255, 120),
                (false, false) => Color(255, 255, 255, 50),
            };
            hud::rect(x, 650., 26., 26., color);
            hud::text_with(
                x + 13.,
                652.,
                16.,
                Color(0, 0, 0, 220),
                0.5,
                hud::Face::Bold,
                &kills.to_string(),
            );
        }
        if let Some(next) = self.rewards.first() {
            hud::text_with(
                44.,
                616.,
                16.,
                Color(140, 220, 120, 255),
                0.,
                hud::Face::Bold,
                &format!("{} - D-pad Right / 5", next.name()),
            );
        }
        self.draw_minimap();
        // Popups float up and fade.
        for p in &mut self.popups {
            let a = (p.left * 4).min(255) as u8;
            hud::text_with(
                640.,
                p.y,
                22.,
                p.color.with_alpha(a),
                0.5,
                hud::Face::Bold,
                &p.text,
            );
            p.left -= 1;
            p.y -= 0.3;
        }
        self.popups.retain(|p| p.left > 0);
    }

    fn draw_minimap(&self) {
        let range = if self.uav > 0 {
            MAP_RANGE * 1.6
        } else {
            MAP_RANGE
        };
        let scale = MAP_SIZE / (2. * range);
        let centre = Vec2::new(MAP_X + MAP_SIZE / 2., MAP_Y + MAP_SIZE / 2.);
        hud::rect(
            MAP_X - 3.,
            MAP_Y - 3.,
            MAP_SIZE + 6.,
            MAP_SIZE + 6.,
            Color(20, 26, 20, 200),
        );
        hud::rect(MAP_X, MAP_Y, MAP_SIZE, MAP_SIZE, Color(40, 52, 40, 200));
        // The map turns with Sora: his facing is up.
        let (s, c) = (self.yaw.sin(), self.yaw.cos());
        let here = Vec2::new(self.position.x, self.position.z);
        let to_map = |p: Vec2| {
            let d = p - here;
            // Ahead (sin yaw, cos yaw) maps to up; right (-cos yaw, sin yaw)... to the right.
            let ahead = d.x * s + d.y * c;
            let right = -d.x * c + d.y * s;
            centre + Vec2::new(right, -ahead) * scale
        };
        let inside = |p: Vec2| {
            (p.x - centre.x).abs() <= MAP_SIZE / 2. && (p.y - centre.y).abs() <= MAP_SIZE / 2.
        };
        let floor = Color(120, 140, 110, 150);
        let mut vertices = Vec::new();
        for tri in &self.floors {
            let m = tri.map(to_map);
            if !m.iter().all(|p| inside(*p)) {
                continue;
            }
            for p in m {
                vertices.push(hud::Vertex {
                    x: p.x,
                    y: p.y,
                    u: 0.,
                    v: 0.,
                    color: floor,
                });
            }
        }
        for chunk in vertices.chunks(3 * 4000) {
            hud::triangles(None, chunk, false);
        }
        // The Heartless: red dots (all of them while a UAV is up, else those
        // in range).
        for e in enemies::all().into_iter().filter(|e| e.alive) {
            let p = to_map(Vec2::new(e.position[0], e.position[2]));
            if inside(p) {
                hud::rect(p.x - 3.5, p.y - 3.5, 7., 7., Color(230, 40, 40, 255));
            }
        }
        if self.uav > 0 {
            let sweep = ((self.uav % 120) as f32 / 120.) * MAP_SIZE;
            hud::rect(
                MAP_X + MAP_SIZE - sweep,
                MAP_Y,
                2.,
                MAP_SIZE,
                Color(140, 220, 120, 160),
            );
            hud::text_with(
                MAP_X,
                MAP_Y + MAP_SIZE + 8.,
                14.,
                Color(140, 220, 120, 255),
                0.,
                hud::Face::Bold,
                "UAV",
            );
        }
        // Sora: a yellow arrow at the centre, pointing up.
        let (x, y) = (centre.x, centre.y);
        let me = Color(255, 220, 60, 255);
        let arrow = [
            hud::Vertex {
                x,
                y: y - 8.,
                u: 0.,
                v: 0.,
                color: me,
            },
            hud::Vertex {
                x: x - 6.,
                y: y + 6.,
                u: 0.,
                v: 0.,
                color: me,
            },
            hud::Vertex {
                x: x + 6.,
                y: y + 6.,
                u: 0.,
                v: 0.,
                color: me,
            },
        ];
        hud::triangles(None, &arrow, false);
    }
}

/// A thick line as two triangles.
fn line(x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: Color) {
    let d = Vec2::new(x1 - x0, y1 - y0).normalize_or_zero();
    let n = Vec2::new(-d.y, d.x) * (w / 2.);
    let v = |p: Vec2| hud::Vertex {
        x: p.x,
        y: p.y,
        u: 0.,
        v: 0.,
        color,
    };
    let (a, b) = (Vec2::new(x0, y0), Vec2::new(x1, y1));
    hud::triangles(
        None,
        &[v(a + n), v(b + n), v(b - n), v(a + n), v(b - n), v(a - n)],
        false,
    );
}

/// The room's floors (triangles facing up) in top view.
fn read_floors() -> Vec<[Vec2; 3]> {
    world::triangles()
        .into_iter()
        .filter_map(|t| {
            let [a, b, c] = t.map(Vec3::from_array);
            let n = (b - a).cross(c - a).normalize_or_zero();
            (n.y.abs() > 0.7).then(|| [a, b, c].map(|p| Vec2::new(p.x, p.z)))
        })
        .collect()
}

/// Where a ray first meets an upright cylinder (its base at `base`), as a
/// distance along the ray; 0 when it starts inside (a Heartless at Sora's
/// feet is still hit).
fn ray_cylinder(from: Vec3, dir: Vec3, base: Vec3, radius: f32, height: f32) -> Option<f32> {
    let o = Vec2::new(from.x - base.x, from.z - base.z);
    let d = Vec2::new(dir.x, dir.z);
    let a = d.length_squared();
    let c = o.length_squared() - radius * radius;
    // The span of t inside the circle (seen from above).
    let (mut lo, mut hi) = if a < 1e-8 {
        if c > 0. {
            return None;
        }
        (f32::NEG_INFINITY, f32::INFINITY)
    } else {
        let b = 2. * o.dot(d);
        let disc = b * b - 4. * a * c;
        if disc < 0. {
            return None;
        }
        let r = disc.sqrt();
        ((-b - r) / (2. * a), (-b + r) / (2. * a))
    };
    // ... and between the cylinder's bottom and top.
    let y = from.y - base.y;
    if dir.y.abs() < 1e-8 {
        if !(0.0..=height).contains(&y) {
            return None;
        }
    } else {
        let (t0, t1) = ((0. - y) / dir.y, (height - y) / dir.y);
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    lo = lo.max(0.);
    (lo <= hi).then_some(lo)
}
