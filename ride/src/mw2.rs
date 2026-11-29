//! MW2 mode: Sora seen from his own eyes,
//! moving and aiming as in Modern Warfare 2, shooting the room's Heartless,
//! kill streaks with their points, and a minimap that shows him and the
//! Heartless (red) in the KH2 room. No MW2 map is ever loaded.
//!
//! MW2's own sounds and HUD art come from the player's own install folder
//! (the mod's optional `mw2` need, see `mw2_assets`); without it the mode is
//! silent and its HUD is drawn plainly. The gun, hands and animations are a
//! later part.

use bevy::math::{Mat4, Quat, Vec2, Vec3};
use kh2mod::input::{
    self, Axis, Button, Key, axis, button_down, button_pressed, key_down, key_pressed,
};
use kh2mod::{Color, attack, camera, control, enemies, hud, player, sound, world};

use crate::mw2_arms;
use crate::mw2_assets::{Assets, Picture, UNIT};
use crate::mw2_view;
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
/// Points a rank on the XP bar (MW2's bar fills toward the next rank).
const XP_STEP: u32 = 1000;
/// The score a full score bar stands for (MW2's team deathmatch limit).
const SCORE_LIMIT: u32 = 7500;
/// Ticks a kill stays in the kill feed.
const FEED_TICKS: u32 = 300;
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
/// The reload's sounds, at ticks left of the 130: lift, magazine out,
/// magazine in, bolt.
const RELOAD_SOUNDS: [(u32, &str); 4] = [
    (RELOAD_TICKS, "reload_lift"),
    (RELOAD_TICKS - 22, "reload_out"),
    (RELOAD_TICKS - 72, "reload_in"),
    (RELOAD_TICKS - 104, "reload_bolt"),
];
/// Field units between footsteps, walking and sprinting.
const STRIDE: f32 = 70.;
const SPRINT_STRIDE: f32 = 95.;
/// The squad's call-outs: at most one in this many ticks.
const CALLOUT_TICKS: u32 = 150;
/// A Heartless this near and ahead is "contact".
const CONTACT_RANGE: f32 = 1500.;
/// Ticks the damage overlay shows after a hit.
const DAMAGE_TICKS: u32 = 70;
/// The earned-streak splash's ticks.
const SPLASH_TICKS: u32 = 170;
/// MW2's fonts: the ammo count's, the messages', the small hints'.
const BIG: &str = "fonts/hudBigFont";
const OBJECTIVE: &str = "fonts/objectiveFont";
const SMALL: &str = "fonts/hudSmallFont";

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

    /// Its stinger and announcer line when earned, and the announcer's
    /// line when used (`mw2_assets` names).
    fn sounds(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Streak::Uav => ("earned_uav", "vo_earned_uav", "vo_use_uav"),
            Streak::CarePackage => ("earned_care", "vo_earned_care", "vo_use_care"),
            Streak::Predator => ("earned_predator", "vo_earned_predator", "vo_use_predator"),
        }
    }

    /// Its icon: earned, not earned, and ready (an animated dpad sheet).
    fn icons(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Streak::Uav => ("specialty_uav", "specialty_uav_locked", "dpad_ks_uav"),
            Streak::CarePackage => (
                "specialty_care_package",
                "specialty_care_package_locked",
                "dpad_care_package",
            ),
            Streak::Predator => (
                "specialty_predator_missile",
                "specialty_predator_missile_locked",
                "dpad_hellfire_missile",
            ),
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
    /// A test run: aim at the nearest Heartless, fire and use rewards
    /// without input (the `test-mw2.txt` hook).
    pub test: bool,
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
    /// MW2's sounds and pictures (empty without the install).
    assets: Assets,
    /// The install's art is there: draw MW2's HUD, not the plain one.
    art: bool,
    /// Sounds waiting to play: ticks left, name, gain.
    queue: Vec<(u32, &'static str, f32)>,
    volume: f32,
    callouts: bool,
    /// Ticks until the squad may speak again, and who spoke last (0
    /// Donald, 1 Goofy).
    callout_wait: u32,
    last_speaker: u8,
    /// Distance walked since the last footstep; ticks sprinting.
    stride: f32,
    sprinting: u32,
    /// Ticks until the next heartbeat while hurt, and whether hurt.
    heartbeat: u32,
    hurt: bool,
    /// Heartless already called out in this area.
    seen: Vec<u32>,
    /// The damage overlay's ticks left and where the blow came from (a
    /// direction in the field, None: unknown).
    damage: u32,
    damage_from: Option<Vec2>,
    /// The earned-streak splash.
    splash: Option<(Streak, u32)>,
    /// The Care Package on its way (ticks to landing).
    care: Option<u32>,
    /// The last shot's tail, cut by the next shot so a burst keeps few
    /// voices playing (the hit marker's tick must never be the one dropped).
    tail: Option<sound::Voice>,
    /// Sora's kills in the kill feed: ticks left each, newest first.
    feed: Vec<u32>,
    /// The Heartless' score on MW2's score bar: a kill's points for each
    /// time they knocked Sora out.
    enemy_score: u32,
    /// The install's pieces are being handed (a long tick was asked for),
    /// and have been handed, to the game.
    warming: bool,
    warmed: bool,
    /// What the view model is told this tick: a shot, a reload begun.
    view_input: mw2_view::Input,
    /// The running reload: its length in ticks and its sounds (ticks from
    /// its start, sound).
    reload_total: u32,
    reload_sounds: Vec<(u32, &'static str)>,
    /// Sora's bind skeleton (read once a skeleton).
    bind: Vec<Mat4>,
    parents: Vec<i32>,
}

impl Default for Mw2 {
    fn default() -> Mw2 {
        Mw2 {
            test: false,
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
            assets: Assets::default(),
            art: false,
            queue: Vec::new(),
            volume: 1.,
            callouts: true,
            callout_wait: 0,
            last_speaker: 0,
            stride: 0.,
            sprinting: 0,
            heartbeat: 0,
            hurt: false,
            seen: Vec::new(),
            damage: 0,
            damage_from: None,
            splash: None,
            care: None,
            tail: None,
            feed: Vec::new(),
            enemy_score: 0,
            warming: false,
            warmed: false,
            view_input: mw2_view::Input::default(),
            reload_total: RELOAD_TICKS,
            reload_sounds: Vec::new(),
            bind: Vec::new(),
            parents: Vec::new(),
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

    /// MW2's sounds and pictures are in the cache (prepared at the start).
    pub fn use_install(&mut self) {
        self.art = true;
    }

    /// Nothing is left to hand to the game before MW2 mode can start.
    pub fn ready(&self) -> bool {
        !self.art || self.warmed
    }

    /// Hands MW2's sounds and pictures to the game ahead of the first use,
    /// in a tick of its own that is allowed to be a long one (called each
    /// field tick while MW2 mode is off).
    pub fn warm(&mut self) {
        if !self.art || self.warmed {
            return;
        }
        if self.warming {
            self.assets.upload();
            self.warmed = true;
        } else if kh2mod::tick_budget(4000) {
            self.warming = true;
        }
    }

    /// Plays an MW2 sound at the mode's volume (nothing without the install).
    fn play(&mut self, name: &str, gain: f32) {
        let _ = self.assets.play(name, gain * self.volume, 0.);
    }

    /// Text in MW2's own font when the install is there, else the game's
    /// (`font` one of `mw2_assets::FONTS`).
    #[allow(clippy::too_many_arguments)]
    fn write(&self, font: &str, x: f32, y: f32, size: f32, color: Color, align: f32, text: &str) {
        if !(self.art && self.assets.text(font, x, y, size, color, align, text)) {
            let face = if font.ends_with("SmallFont") {
                hud::Face::Body
            } else {
                hud::Face::Bold
            };
            hud::text_with(x, y, size, color, align, face, text);
        }
    }

    /// A line of the mod's own (the notices) in MW2's message font.
    pub fn notice(&self, x: f32, y: f32, size: f32, color: Color, text: &str) {
        self.write(OBJECTIVE, x, y, size, color, 0.5, text);
    }

    /// Plays a sound a few ticks from now.
    fn later(&mut self, ticks: u32, name: &'static str, gain: f32) {
        self.queue.push((ticks, name, gain));
    }

    /// A squad call-out ("reload", "contact", "kill") from Donald or Goofy,
    /// as MW2's teammates call out: `chance` of it, one at a time, never too
    /// often. Donald is heard on the left, Goofy on the right (the game does
    /// not tell a mod where the party stands).
    fn callout(&mut self, what: &str, chance: f32) {
        if !self.callouts || self.callout_wait > 0 || self.random() * 0.5 + 0.5 > chance {
            return;
        }
        // Mostly the other one than last time.
        let speaker = if self.random() < -0.2 {
            self.last_speaker
        } else {
            1 - self.last_speaker
        };
        self.last_speaker = speaker;
        let (who, pan) = if speaker == 0 {
            ("donald", -0.3)
        } else {
            ("goofy", 0.3)
        };
        let name = format!("{who}_{what}");
        if self.assets.play(&name, 0.9 * self.volume, pan).is_some() {
            self.callout_wait = CALLOUT_TICKS;
        }
    }

    pub fn enter(&mut self) {
        self.active = true;
        if self.art {
            self.assets.upload();
        }
        self.seen.clear();
        self.damage = 0;
        self.splash = None;
        self.play("raise", 0.8);
        if let Some(v) = self.assets.view() {
            v.raise();
        }
        self.position = Vec3::from_array(player::position());
        self.yaw = player::yaw();
        self.pitch = 0.;
        self.vertical = 0.;
        self.grounded = true;
        self.ads = false;
        self.reloading = 0;
        self.floors = read_floors();
        control::lock(true);
        control::hide_weapon(true);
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
        self.care = None;
        self.queue.clear();
        control::lock(false);
        control::hide_weapon(false);
        control::clear_pose();
        camera::release();
        hud::hide(0);
        input::capture_mouse(false);
    }

    /// Sora moved to another area (or the game put him somewhere): pick up
    /// his place and the new room's floors on the next running tick.
    pub fn area_changed(&mut self) {
        self.resync = true;
        self.seen.clear();
    }

    /// Sora lost HP: MW2's damage overlay, pointing at the nearest
    /// Heartless (the game does not say who struck).
    pub fn hit(&mut self) {
        if !self.active {
            return;
        }
        self.damage = DAMAGE_TICKS;
        let here = Vec2::new(self.position.x, self.position.z);
        self.damage_from = enemies::all()
            .into_iter()
            .filter(|e| e.alive)
            .map(|e| Vec2::new(e.position[0], e.position[2]) - here)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
    }

    /// An enemy lost HP: at 0 it is a kill even when the game reuses its
    /// slot for the next Heartless before it is ever seen defeated.
    pub fn dealt(&mut self, enemy: u32, _damage: i32) {
        if !self.active {
            return;
        }
        let hp = enemies::all()
            .into_iter()
            .find(|e| e.id == enemy)
            .map(|e| e.hp);
        if hp.is_some_and(|hp| hp <= 0) {
            self.enemy_defeated(enemy);
        }
    }

    /// Sora was knocked out: the streak is lost, as on dying in MW2.
    pub fn died(&mut self) {
        self.streak = 0;
        if self.active {
            self.enemy_score += KILL_POINTS;
            self.play("death", 1.);
        }
    }

    /// An enemy fell: a kill of Sora's when his shots hit it lately (the
    /// party's kills earn nothing, as a teammate's kill in MW2).
    pub fn enemy_defeated(&mut self, enemy: u32) {
        if !self.active {
            return;
        }
        let now = kh2mod::tick();
        self.hits
            .retain(|&(_, t)| now.saturating_sub(t) <= CREDIT_TICKS);
        let Some(i) = self.hits.iter().position(|&(id, _)| id == enemy) else {
            return;
        };
        self.hits.remove(i);
        self.score += KILL_POINTS;
        self.streak += 1;
        // Scavenger: a kill gives back a magazine.
        self.reserve = (self.reserve + MAGAZINE).min(RESERVE * 2);
        self.popup(format!("+{KILL_POINTS}"), Color(255, 230, 90, 255));
        self.feed.insert(0, FEED_TICKS);
        self.feed.truncate(4);
        let mut earned = false;
        for (kills, reward) in Streak::ALL {
            if self.streak == kills {
                earned = true;
                self.rewards.push(reward);
                self.splash = Some((reward, SPLASH_TICKS));
                if !self.art {
                    self.say(
                        &format!("{} ready", reward.name()),
                        Color(255, 255, 255, 255),
                    );
                }
                // MW2's stinger, then the announcer.
                let (stinger, voice, _) = reward.sounds();
                self.play(stinger, 0.9);
                self.later(40, voice, 1.);
            }
        }
        if !earned {
            self.callout("kill", 0.5);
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
        self.volume = o.volume;
        self.callouts = o.callouts;
        if let Some(v) = self.assets.view() {
            v.attach(o.attachment);
        }
        self.callout_wait = self.callout_wait.saturating_sub(1);
        self.damage = self.damage.saturating_sub(1);
        self.feed.iter_mut().for_each(|t| *t = t.saturating_sub(1));
        self.feed.retain(|&t| t > 0);
        if let Some((_, left)) = &mut self.splash {
            *left -= 1;
            if *left == 0 {
                self.splash = None;
            }
        }
        let mut due = Vec::new();
        self.queue.retain_mut(|(left, name, gain)| {
            *left = left.saturating_sub(1);
            if *left == 0 {
                due.push((*name, *gain));
            }
            *left > 0
        });
        for (name, gain) in due {
            self.play(name, gain);
        }
        self.health_sounds();
        self.spot_heartless();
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
        self.draw_gun(true, o.sora_arms);
        if o.hud {
            self.draw_hud(o);
        }
    }

    /// MW2's low-health heartbeat and breathing under a third of Sora's HP,
    /// and a breath of relief when he is better.
    fn health_sounds(&mut self) {
        let (hp, max) = (player::hp(), player::max_hp());
        if max <= 0 {
            return;
        }
        let hurt = hp > 0 && hp * 3 < max;
        if hurt {
            self.heartbeat = self.heartbeat.saturating_sub(1);
            if self.heartbeat == 0 {
                self.heartbeat = 66;
                self.play("heartbeat", 0.8);
                if kh2mod::tick().is_multiple_of(2) {
                    self.later(20, "hurt_breath", 0.6);
                }
            }
        } else if self.hurt && hp > 0 {
            self.play("better_breath", 0.6);
        }
        self.hurt = hurt;
    }

    /// The first time a Heartless comes near and ahead in this area, the
    /// squad calls "contact".
    fn spot_heartless(&mut self) {
        let forward = Vec2::new(self.yaw.sin(), self.yaw.cos());
        let here = Vec2::new(self.position.x, self.position.z);
        let mut spotted = false;
        for e in enemies::all().into_iter().filter(|e| e.alive) {
            if self.seen.contains(&e.id) {
                continue;
            }
            let d = Vec2::new(e.position[0], e.position[2]) - here;
            if d.length() < CONTACT_RANGE && d.normalize_or_zero().dot(forward) > 0.6 {
                self.seen.push(e.id);
                spotted = true;
            }
        }
        if spotted {
            self.callout("contact", 0.8);
        }
    }

    /// While a menu is open: hold the view, draw nothing new.
    pub fn hold(&mut self, o: &options::Mw2) {
        self.view(o);
        self.draw_gun(false, o.sora_arms);
    }

    fn look(&mut self, o: &options::Mw2) {
        let keys = |neg: Key, pos: Key| key_down(pos) as i32 as f32 - key_down(neg) as i32 as f32;
        let x = axis(Axis::RightX) + keys(Key::Left, Key::Right);
        if self.test {
            self.aim_at_nearest();
        }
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
        let was_ads = self.ads;
        // A test run aims for three seconds in every eight.
        let trigger = axis(Axis::L2) > 0.5
            || key_down(Key::MouseRight)
            || (self.test && kh2mod::tick() % 480 >= 300);
        if o.hold_to_aim {
            self.ads = trigger && self.reloading == 0;
        } else if button_pressed(Button::L2) || key_pressed(Key::MouseRight) {
            self.ads = !self.ads;
        }
        if self.reloading > 0 {
            self.ads = false;
        }
        if self.ads != was_ads {
            self.play(if self.ads { "ads_in" } else { "ads_out" }, 0.5);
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
        let was_grounded = self.grounded;
        if self.grounded && jump {
            self.vertical = JUMP;
            self.grounded = false;
            self.play("jump", 0.6);
        }
        let falling = self.vertical;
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
        if self.grounded && !was_grounded && falling < -2. {
            self.play("land", 0.8);
            self.stride = 0.;
        }
        // Footsteps by the distance walked; a breath after a long sprint.
        if self.grounded {
            self.stride += step.with_y(0.).length();
            let stride = if sprint { SPRINT_STRIDE } else { STRIDE };
            if self.stride >= stride {
                self.stride = 0.;
                let gain = if self.ads { 0.35 } else { 0.6 };
                self.play("step", gain);
                if sprint {
                    self.play("gear", 0.3);
                }
            }
        }
        self.view_input.sprinting = sprint && step.length_squared() > 1.;
        if sprint && step.length_squared() > 1. {
            self.sprinting += 1;
        } else {
            if self.sprinting > 150 {
                self.play("sprint_breath", 0.6);
            }
            self.sprinting = 0;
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
            let elapsed = self.reload_total.saturating_sub(self.reloading);
            let due: Vec<&'static str> = self
                .reload_sounds
                .iter()
                .filter(|(at, _)| *at == elapsed)
                .map(|(_, name)| *name)
                .collect();
            for name in due {
                self.play(name, 0.8);
            }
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
            // MW2's own reload when the install gave it: its length and the
            // moments its animation names its sounds at.
            let empty = self.magazine == 0;
            let from_view = self.assets.view().and_then(|v| v.reload(empty));
            match from_view {
                Some((ticks, notes)) => {
                    self.reload_total = ticks.max(1);
                    self.reload_sounds = notes
                        .iter()
                        .filter_map(|(at, name)| {
                            let sound = if name.contains("clipout") {
                                "reload_out"
                            } else if name.contains("clipin") {
                                "reload_in"
                            } else if name.contains("chamber") {
                                "reload_bolt"
                            } else if name.contains("lift") {
                                "reload_lift"
                            } else {
                                return None;
                            };
                            Some((*at, sound))
                        })
                        .collect();
                }
                None => {
                    self.reload_total = RELOAD_TICKS;
                    self.reload_sounds = RELOAD_SOUNDS
                        .iter()
                        .map(|(left, name)| (RELOAD_TICKS - left, *name))
                        .collect();
                }
            }
            self.reloading = self.reload_total;
            self.view_input.reload = Some(empty);
            self.callout("reload", 0.7);
            return;
        }
        let fire = axis(Axis::R2) > 0.5
            || key_down(Key::MouseLeft)
            || button_down(Button::R1)
            || (self.test && kh2mod::tick() % 480 < 150);
        if !fire || self.cooldown > 0 {
            return;
        }
        if self.magazine == 0 {
            // Out of everything: the trigger clicks.
            self.cooldown = 20;
            self.play("dry_fire", 0.8);
            return;
        }
        self.cooldown = FIRE_TICKS;
        self.magazine -= 1;
        self.view_input.fired = true;
        self.play("fire", 0.9);
        if let Some(v) = self.tail.take() {
            v.stop();
        }
        self.tail = self.assets.play("fire_tail", 0.3 * self.volume, 0.);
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
                    self.play("hit_marker", 0.9);
                }
            }
        }
    }

    /// D-pad Right (or 5) uses the oldest earned streak reward (not 4: the
    /// game's Start key on PC).
    fn use_streak(&mut self) {
        if let Some((at, left)) = &mut self.predator {
            *left -= 1;
            let (at, left) = (*at, *left);
            if left == 45 {
                self.play("predator_boost", 0.8);
            }
            if left == 0 {
                self.predator = None;
                self.blast = Some((at, BLAST_TICKS));
                self.play("explosion", 1.);
                self.say("Predator Missile hit", Color(255, 120, 80, 255));
            }
        }
        if let Some(left) = &mut self.care {
            *left -= 1;
            if *left == 0 {
                self.care = None;
                self.play("care_drop", 1.);
                // The crate's usual gifts, at once (no crate is drawn yet).
                self.magazine = MAGAZINE;
                self.reserve = RESERVE * 2;
                control::set_hp(player::max_hp());
                self.say("Care Package: ammo and health", Color(140, 220, 120, 255));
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
        if self.uav > 0 && self.uav % 120 == 119 {
            // The sweep's ping as it passes.
            self.play("uav_ping", 0.4);
        }
        let test_use = self.test && kh2mod::tick().is_multiple_of(300);
        if !(button_pressed(Button::Right) || key_pressed(Key::Digit5) || test_use)
            || self.rewards.is_empty()
        {
            return;
        }
        let reward = self.rewards.remove(0);
        self.play("call_in", 0.7);
        self.later(30, reward.sounds().2, 1.);
        match reward {
            Streak::Uav => {
                self.uav = UAV_TICKS;
                self.say("UAV online", Color(140, 220, 120, 255));
            }
            Streak::CarePackage => {
                // Marker smoke, then the crate lands: its usual gifts (a
                // stand-in until the helicopter and crate can be drawn).
                self.play("care_smoke", 0.4);
                self.care = Some(150);
                self.say("Care Package inbound", Color(140, 220, 120, 255));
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
                self.play("predator_launch", 0.8);
                self.say("Predator Missile inbound", Color(255, 120, 80, 255));
            }
        }
    }

    /// Test runs: turn toward the nearest live Heartless.
    fn aim_at_nearest(&mut self) {
        let eye = self.eye();
        let nearest = enemies::all()
            .into_iter()
            .filter(|e| e.alive)
            .map(|e| Vec3::from_array(e.position) + Vec3::Y * (TARGET_HEIGHT * 0.5) - eye)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
        if let Some(d) = nearest {
            self.yaw = d.x.atan2(d.z);
            self.pitch = (d.y / d.with_y(0.).length().max(1.)).atan();
        }
    }

    /// The view model for this tick: MW2's animation goes on (`step`), the
    /// hands that hold the rifle are posed (Sora's own arms, or MW2's), and
    /// the rifle is drawn.
    fn draw_gun(&mut self, step: bool, sora_arms: bool) {
        let pitch = (self.pitch + self.kick).min(1.45);
        let forward = forward_of(self.yaw, pitch);
        let right = Vec3::new(-self.yaw.cos(), 0., self.yaw.sin());
        let up = right.cross(forward);
        let eye = self.eye();
        let mut input = std::mem::take(&mut self.view_input);
        input.aim = self.ads_blend;
        if let Some(v) = self.assets.view() {
            if step {
                v.tick(input);
            }
            v.settle();
        }
        let held = self.pose_sora(sora_arms);
        if let Some(v) = self.assets.view() {
            v.own_hands = !held;
            // Sora's hands are in the room's own depth: the rifle with them.
            v.draw(eye, right, up, forward, !held);
        }
    }

    fn view(&self, o: &options::Mw2) {
        let rotation = Quat::from_rotation_y(self.yaw + std::f32::consts::PI)
            * Quat::from_rotation_x((self.pitch + self.kick).min(1.45));
        let m = Mat4::from_rotation_translation(rotation, self.eye());
        let fov = vertical_fov(o.fov as f32) * (1. - 0.3 * self.ads_blend);
        camera::set_matrix(&m.to_cols_array(), fov);
    }

    /// Sora's body in first person: his own arms on the rifle where MW2's
    /// animation puts its hands (`sora_arms`, with the view model and his
    /// usual skeleton), the rest of him shrunk away; else all of him.
    /// True when his arms hold the rifle.
    fn pose_sora(&mut self, sora_arms: bool) -> bool {
        let n = player::bone_count();
        if n == 0 {
            return false;
        }
        if sora_arms && self.assets.view().is_some() {
            if self.bind.len() != n {
                self.bind = player::rest_bones()
                    .iter()
                    .map(Mat4::from_cols_array)
                    .collect();
                self.parents = player::bone_parents();
            }
            if mw2_arms::fits(&self.bind, &self.parents) {
                // MW2's joints (inches from the eye: x forward, y left, z
                // up) in Sora's root's space (his left on +X, facing +Z).
                let pitch = (self.pitch + self.kick).min(1.45);
                let (sin, cos) = pitch.sin_cos();
                let view = self.assets.view();
                let joint = |name: &str| {
                    let p = view.as_ref()?.joint(name)? * mw2_view::INCH;
                    Some(Vec3::new(
                        p.y,
                        EYE + p.z * cos + p.x * sin,
                        p.x * cos - p.z * sin,
                    ))
                };
                if let Some(pose) = mw2_arms::pose(&self.bind, &self.parents, &joint) {
                    control::set_pose(&pose);
                    return true;
                }
            }
        }
        let tiny = Mat4::from_scale(Vec3::splat(1e-4)).to_cols_array();
        control::set_pose(&vec![tiny; n]);
        false
    }

    fn draw_hud(&mut self, o: &options::Mw2) {
        if self.art && self.assets.picture("hud_weaponbar").is_some() {
            self.draw_art_hud(o);
            self.draw_popups();
            return;
        }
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
        self.draw_popups();
    }

    /// Popups float up and fade.
    fn draw_popups(&mut self) {
        let mut popups = std::mem::take(&mut self.popups);
        for p in &mut popups {
            let a = (p.left * 4).min(255) as u8;
            self.write(
                OBJECTIVE,
                640.,
                p.y,
                22.,
                p.color.with_alpha(a),
                0.5,
                &p.text,
            );
            p.left -= 1;
            p.y -= 0.3;
        }
        popups.retain(|p| p.left > 0);
        self.popups = popups;
    }

    /// MW2's HUD from the install: every item where MW2's own HUD menus
    /// (`ui_mp/hud_720`) put it, with the pictures and colours they name.
    /// The menus' rectangles are in MW2's virtual 640 x 480 screen from an
    /// edge of the screen; what MW2's code draws into them (the bullets,
    /// the count, the compass, the scores) is drawn here the same way.
    fn draw_art_hud(&mut self, o: &options::Mw2) {
        let a = &self.assets;
        let canvas = hud::canvas();
        let [left, top, right, bottom] = canvas;
        let white = Color(255, 255, 255, 235);
        // The damage overlay: blood at the screen's edges and an arc
        // toward where the blow came from.
        if self.damage > 0 {
            let f = self.damage as f32 / DAMAGE_TICKS as f32;
            if let Some(p) = a.picture("blood_splatter") {
                image(
                    p,
                    left,
                    top,
                    right - left,
                    bottom - top,
                    [0., 0., 1., 1.],
                    Color(255, 255, 255, (f * 220.) as u8),
                );
            }
            if let (Some(p), Some(from)) = (a.picture("hit_direction"), self.damage_from) {
                // The blow's direction relative to the view: up is ahead.
                let (s, c) = (self.yaw.sin(), self.yaw.cos());
                let ahead = from.x * s + from.y * c;
                let side = -from.x * c + from.y * s;
                let angle = side.atan2(ahead);
                let r = 150.;
                rotated(
                    p,
                    640. + angle.sin() * r,
                    360. - angle.cos() * r,
                    128.,
                    64.,
                    angle,
                    Color(255, 255, 255, (f * 255.) as u8),
                );
            }
        }
        // MW2's hip crosshair (drawn by its code, not a menu): four short
        // ticks well apart, opening with the kick, gone when aiming.
        if self.ads_blend < 0.5 {
            let gap = 20. + 40. * (1. - self.ads_blend) + self.kick * 300.;
            let (cx, cy, t, w) = (640., 360., 7., 2.);
            let tick = Color(255, 255, 255, 200);
            hud::rect(cx - gap - t, cy - w / 2., t, w, tick);
            hud::rect(cx + gap, cy - w / 2., t, w, tick);
            hud::rect(cx - w / 2., cy - gap - t, w, t, tick);
            hud::rect(cx - w / 2., cy + gap, w, t, tick);
        }
        if self.hit_marker > 0
            && o.hit_markers
            && let Some(p) = a.picture("damage_feedback")
        {
            // The marker is the picture's top half (a square cross).
            let alpha = (self.hit_marker * 25).min(255) as u8;
            image(
                p,
                620.,
                340.,
                40.,
                40.,
                [0., 0., 1., 0.5],
                Color(255, 255, 255, alpha),
            );
        }
        // A menu item's picture in its place and colour.
        let item = |slot: &str, picture: &str| {
            if let (Some(s), Some(p)) = (a.slot(slot), a.picture(picture)) {
                let [x, y, w, h] = s.place(canvas);
                image(p, x, y, w, h, [0., 0., 1., 1.], s.tint(1.));
            }
        };
        // minimap_fullscreen.
        if let Some(s) = a.slot("minimap") {
            let back = a
                .slot("minimap_back")
                .map_or(Color(0, 0, 0, 140), |b| b.tint(1.));
            self.draw_art_minimap(s.place(canvas), back);
        }
        // scorebar_hd: the bar, the team's emblem, the two score rows (the
        // top one Sora's, the bottom one the Heartless': 100 for each time
        // they knocked him out) and who is ahead.
        item("scorebar", "hud_scorebar");
        item("emblem", "faction_128_rangers");
        let rows = [
            ("top", self.score, "hud_scorebar_topbar"),
            ("bottom", self.enemy_score, "hud_scorebar_bottombar"),
        ];
        for (row, score, bar) in rows {
            item(&format!("{row}_bg"), &format!("{bar}_bg"));
            item(
                &format!("{row}_cap_bg"),
                &format!("{}cap_bg", bar.trim_end_matches("bar")),
            );
            // The bar grows with the score (MW2's team deathmatch ends at
            // 7500), its cap riding its end.
            if let (Some(s), Some(p)) = (a.slot(row), a.picture(bar)) {
                let [x, y, w, h] = s.place(canvas);
                let w = w * (score as f32 / SCORE_LIMIT as f32).min(1.);
                image(p, x, y, w, h, [0., 0., 1., 1.], s.tint(1.));
                let cap = format!("{row}_cap");
                if let (Some(c), Some(cp)) = (
                    a.slot(&cap),
                    a.picture(&format!("{}cap", bar.trim_end_matches("bar"))),
                ) {
                    let [_, cy, cw, ch] = c.place(canvas);
                    image(cp, x + w, cy, cw, ch, [0., 0., 1., 1.], c.tint(1.));
                }
            }
        }
        let status = match self.score.cmp(&self.enemy_score) {
            std::cmp::Ordering::Greater => ("winning", "WINNING"),
            std::cmp::Ordering::Less => ("losing", "LOSING"),
            std::cmp::Ordering::Equal => ("tied", "TIED"),
        };
        // Menu text sits on the bottom of its rectangle; these are MW2's
        // small HUD font at scale 1/3 (16 virtual units tall).
        let small = 48. / 3. * UNIT;
        if let Some(s) = a.slot(status.0) {
            let [x, y, _, h] = s.place(canvas);
            a.text_on(SMALL, x, y + h, small, s.tint(1.), 0., status.1);
        }
        item("score_arrow", "hud_arrow_right");
        if let Some(s) = a.slot("score") {
            let [x, y, _, h] = s.place(canvas);
            // Clear of the row's arrow.
            let x = a.slot("score_arrow").map_or(x, |r| {
                let [ax, _, aw, _] = r.place(canvas);
                x.max(ax + aw)
            });
            a.text_on(
                SMALL,
                x,
                y + h,
                small,
                s.tint(1.),
                0.,
                &self.score.to_string(),
            );
            // The second row's score: as far below as its bar is.
            let drop = match (a.slot("top"), a.slot("bottom")) {
                (Some(t), Some(b)) => (b.rect[1] - t.rect[1]) * UNIT,
                _ => 20.,
            };
            a.text_on(
                SMALL,
                x,
                y + h + drop,
                small,
                s.tint(1.),
                0.,
                &self.enemy_score.to_string(),
            );
        }
        // weaponbar_hd: the bar, a bullet for each round leftward from the
        // clip's place (MW2's rifle round picture, 4 virtual units apart,
        // spent rounds faint), the reserve count centred on its place in
        // MW2's big HUD font at scale 0.55, the grenade icons, the compass.
        item("weaponbar", "hud_weaponbar");
        if let (Some(s), Some(p)) = (a.slot("clip"), a.picture("ammo_counter_riflebullet_mp")) {
            let [x, y, _, _] = s.place(canvas);
            for i in 0..MAGAZINE {
                let alpha = if i < self.magazine { 1. } else { 0.3 };
                image(
                    p,
                    x - 4. * UNIT * (i + 1) as f32,
                    y - 10.,
                    9.,
                    20.,
                    [0., 0., 1., 1.],
                    s.tint(alpha),
                );
            }
        }
        if let Some(s) = a.slot("stock") {
            let [x, y, w, h] = s.place(canvas);
            a.text_on(
                BIG,
                x + w / 2.,
                y + h,
                48. * 0.55 * UNIT,
                s.tint(1.),
                0.5,
                &self.reserve.to_string(),
            );
        }
        item("flash_back", "hud_us_flashgrenade");
        item("flash", "hud_us_flashgrenade");
        item("frag", "hud_us_grenade");
        if let (Some(s), Some(p)) = (a.slot("compass"), a.picture("compass_letters")) {
            let [x, y, w, h] = s.place(canvas);
            // The letters' ring through MW2's mask, turning with the view.
            let (cx, cy, scale) = (x + w / 2., y + h / 2., w / 280.);
            let (inner, outer) = (86., 124.);
            let steps = 36;
            let mut vertices = Vec::with_capacity(steps * 6);
            let point = |phi: f32, r: f32| {
                let t = phi - self.yaw;
                hud::Vertex {
                    x: cx + phi.sin() * r * scale,
                    y: cy - phi.cos() * r * scale,
                    u: (140. + t.sin() * r) / 280.,
                    v: (140. - t.cos() * r) / 280.,
                    color: s.tint(a.compass_mask(phi)),
                }
            };
            let half = std::f32::consts::FRAC_PI_2;
            for i in 0..steps {
                let a0 = -half + i as f32 / steps as f32 * 2. * half;
                let a1 = -half + (i + 1) as f32 / steps as f32 * 2. * half;
                let (p0, p1, p2, p3) = (
                    point(a0, inner),
                    point(a0, outer),
                    point(a1, inner),
                    point(a1, outer),
                );
                vertices.extend([p0, p1, p2, p1, p3, p2]);
            }
            hud::triangles(Some(p.texture), &vertices, false);
        }
        // dpad_hd: the waiting kill-streak reward in its slot (MW2's
        // animated icon, an 8 x 4 sheet of frames) with its key.
        if let Some(next) = self.rewards.first()
            && let (Some(s), Some(p)) = (a.slot("slot"), a.picture(next.icons().2))
        {
            let [x, y, w, h] = s.place(canvas);
            let frame = (kh2mod::tick() / 2 % 32) as f32;
            let (c, r) = (frame % 8., (frame / 8.).floor());
            image(
                p,
                x,
                y,
                w,
                h,
                [c / 8., r / 4., (c + 1.) / 8., (r + 1.) / 4.],
                s.tint(1.),
            );
            let key = a
                .slot("slot_key")
                .map_or(Color(255, 255, 0, 255), |k| k.tint(1.));
            a.text_on(
                OBJECTIVE,
                x + w / 2.,
                y + h + 12.,
                48. * 0.25 * UNIT,
                key,
                0.5,
                "5",
            );
        }
        // xpbar_hd: the bar across the bottom, filling toward the next
        // thousand points.
        if let Some(s) = a.slot("xpbar") {
            let [_, y, _, h] = s.place(canvas);
            let w = right - left;
            let layer = |picture: &str, part: f32, tint: Color| {
                if let Some(p) = a.picture(picture) {
                    image(p, left, y, w * part, h, [0., 0., part, 1.], tint);
                }
            };
            layer("720_xpbar_shadow", 1., Color::WHITE);
            layer("720_xpbar_empty", 1., Color::WHITE);
            let fill = a
                .slot("xp_fill")
                .map_or(Color(255, 166, 0, 255), |f| f.tint(1.));
            layer(
                "720_xpbar_solid",
                (self.score % XP_STEP) as f32 / XP_STEP as f32,
                fill,
            );
            layer("720_xpbar_outline", 1., Color::WHITE);
        }
        // The kill feed (MW2's code places it; here above the score bar).
        let feed_y = a
            .slot("scorebar")
            .map_or(bottom - 150., |s| s.place(canvas)[1] - 40.);
        for (k, &t) in self.feed.iter().enumerate() {
            let alpha = (t.min(40) as f32 / 40. * 220.) as u8;
            let y = feed_y - k as f32 * 22.;
            let fx = left + 12.;
            a.text(SMALL, fx, y, 15., Color(255, 255, 255, alpha), 0., "Sora");
            if let Some(p) = a.picture("hud_m4carbine") {
                image(
                    p,
                    fx + 52.,
                    y - 6.,
                    50.,
                    25.,
                    [0., 0., 1., 1.],
                    Color(255, 255, 255, alpha),
                );
            }
            a.text(
                SMALL,
                fx + 110.,
                y,
                15.,
                Color(200, 200, 200, alpha),
                0.,
                "Heartless",
            );
        }
        if self.reloading > 0 {
            self.write(OBJECTIVE, 640., 420., 20., white, 0.5, "Reloading...");
        } else if self.magazine == 0 && self.reserve == 0 {
            self.write(
                OBJECTIVE,
                640.,
                420.,
                20.,
                Color(255, 90, 90, 255),
                0.5,
                "No ammo",
            );
        } else if self.magazine < MAGAZINE / 4 {
            self.write(
                OBJECTIVE,
                640.,
                420.,
                18.,
                Color(255, 220, 90, 255),
                0.5,
                "Press X / R to reload",
            );
        }
        // The earned-streak splash, top centre.
        if let Some((reward, left)) = self.splash
            && let Some(p) = a.picture(reward.icons().0)
        {
            let shown = SPLASH_TICKS - left;
            let alpha = (left.min(shown * 3).min(40) as f32 / 40. * 255.) as u8;
            let size = 96. + 30. * (1. - (shown.min(10) as f32 / 10.));
            image(
                p,
                640. - size / 2.,
                120. - size / 2. + 48.,
                size,
                size,
                [0., 0., 1., 1.],
                Color(255, 255, 255, alpha),
            );
            self.write(
                OBJECTIVE,
                640.,
                230.,
                24.,
                Color(255, 255, 255, alpha),
                0.5,
                reward.name(),
            );
            self.write(
                SMALL,
                640.,
                258.,
                15.,
                Color(255, 255, 255, alpha / 4 * 3),
                0.5,
                "Press D-pad Right / 5 to use",
            );
        }
    }

    /// MW2's minimap in its menu's place (x, y, w, h): its dark backing,
    /// the KH2 room's floors turning with the view, the Heartless as MW2's
    /// red pings, Sora's arrow at the centre and the UAV's sweep.
    fn draw_art_minimap(&self, place: [f32; 4], back: Color) {
        let a = &self.assets;
        let [x, y, size, _] = place;
        let range = if self.uav > 0 {
            MAP_RANGE * 1.6
        } else {
            MAP_RANGE
        };
        let scale = size / (2. * range);
        let centre = Vec2::new(x + size / 2., y + size / 2.);
        hud::rect(x, y, size, size, back);
        let (s, c) = (self.yaw.sin(), self.yaw.cos());
        let here = Vec2::new(self.position.x, self.position.z);
        let to_map = |p: Vec2| {
            let d = p - here;
            let ahead = d.x * s + d.y * c;
            let right = -d.x * c + d.y * s;
            centre + Vec2::new(right, -ahead) * scale
        };
        let inside =
            |p: Vec2| (p.x - centre.x).abs() <= size / 2. && (p.y - centre.y).abs() <= size / 2.;
        let floor = Color(215, 222, 218, 120);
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
        // The UAV's sweep: a bright line with its fading trail.
        if self.uav > 0 {
            let sweep = ((self.uav % 120) as f32 / 120.) * size;
            let sx = x + size - sweep;
            match a.picture("compass_radarline") {
                Some(p) => {
                    let w = 30f32.min(x + size - sx);
                    image(
                        p,
                        sx,
                        y,
                        w,
                        size,
                        [1., 0., 1. - w / 30., 1.],
                        Color(140, 255, 140, 200),
                    );
                }
                None => hud::rect(sx, y, 2., size, Color(140, 220, 120, 160)),
            }
        }
        let enemy = a.picture("compassping_enemyfiring");
        for e in enemies::all().into_iter().filter(|e| e.alive) {
            let p = to_map(Vec2::new(e.position[0], e.position[2]));
            if inside(p) {
                match enemy {
                    // The dot is the middle half of the picture.
                    Some(pic) => image(
                        pic,
                        p.x - 10.,
                        p.y - 10.,
                        20.,
                        20.,
                        [0., 0., 1., 1.],
                        Color::WHITE,
                    ),
                    None => hud::rect(p.x - 3., p.y - 3., 6., 6., Color(230, 40, 40, 255)),
                }
            }
        }
        if let Some(p) = a.picture("compassping_player") {
            image(
                p,
                centre.x - 10.,
                centre.y - 10.,
                20.,
                20.,
                [0., 0., 1., 1.],
                Color::WHITE,
            );
        }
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

/// Part of a picture in a rectangle.
fn image(p: Picture, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], tint: Color) {
    hud::image_part(p.texture, x, y, w, h, uv, tint);
}

/// A whole picture centred on (cx, cy), turned by `angle` (clockwise).
fn rotated(p: Picture, cx: f32, cy: f32, w: f32, h: f32, angle: f32, tint: Color) {
    let (s, c) = angle.sin_cos();
    let corner = |dx: f32, dy: f32, u: f32, v: f32| hud::Vertex {
        x: cx + dx * c - dy * s,
        y: cy + dx * s + dy * c,
        u,
        v,
        color: tint,
    };
    let (hw, hh) = (w / 2., h / 2.);
    let (a, b, cc, d) = (
        corner(-hw, -hh, 0., 0.),
        corner(hw, -hh, 1., 0.),
        corner(-hw, hh, 0., 1.),
        corner(hw, hh, 1., 1.),
    );
    hud::triangles(Some(p.texture), &[a, b, cc, b, d, cc], false);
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
