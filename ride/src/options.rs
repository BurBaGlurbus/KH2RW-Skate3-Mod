//! The mod's settings pages, which the game shows in the camp menu's
//! Abilities list (`mod.json` `"settings"`): Skating and MW2. The choices'
//! order here is the order in `mod.json`.

use kh2mod::input::{Button, Key, button_pressed, key_pressed};
use kh2mod::settings;

/// Skating's ride button (`skate.ride_button`), in `mod.json`'s order.
const RIDE_BUTTONS: [Button; 4] = [Button::L3, Button::R3, Button::Left, Button::Right];
/// Skating's ride key (`skate.ride_key`).
const RIDE_KEYS: [Key; 6] = [Key::J, Key::K, Key::G, Key::T, Key::V, Key::B];
/// MW2 mode's button and key (`mw2.button`, `mw2.key`).
const MW2_BUTTONS: [Button; 4] = [Button::R3, Button::L3, Button::Left, Button::Right];
/// Not M or 4 (the game's own Start keys on PC: they open the camp menu).
const MW2_KEYS: [Key; 5] = [Key::T, Key::G, Key::V, Key::B, Key::M];

/// Skating's settings, read each tick (the player may change them in the
/// camp menu at any time).
#[derive(Clone, Debug, PartialEq)]
pub struct Skating {
    pub enabled: bool,
    /// The Keyblade model the board is (None: the one Sora has drawn).
    pub board: Option<String>,
    pub button: Button,
    pub key: Key,
    pub trick_display: bool,
    /// Skate 3's skater sounds, 0..=1.
    pub volume: f32,
    pub trick_hits: bool,
    pub bail_on_hit: bool,
}

/// MW2 mode's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Mw2 {
    pub enabled: bool,
    pub button: Button,
    pub key: Key,
    pub fov: i32,
    pub sensitivity: i32,
    pub invert: bool,
    /// Aim down sights while the trigger is held (false: it toggles).
    pub hold_to_aim: bool,
    pub hud: bool,
    pub hit_markers: bool,
    /// MW2's sounds, 0..=1.
    pub volume: f32,
    /// Donald and Goofy call out as MW2's squad does (off unless chosen:
    /// by default they only follow Sora, as the party does).
    pub callouts: bool,
    /// What the rifle carries: `mw2.attachment`'s choice, in mod.json's
    /// order (`mw2_view::ATTACHMENTS`).
    pub attachment: usize,
    /// Sora's own arms hold the rifle (false: MW2's hands).
    pub sora_arms: bool,
}

fn pick<T: Copy>(id: &str, list: &[T]) -> T {
    let i = settings::get(id).unwrap_or(0).max(0) as usize;
    list[i.min(list.len() - 1)]
}

/// A toggle, `default` when the game has no such option (an older game).
fn toggle(id: &str, default: bool) -> bool {
    settings::get(id).map_or(default, |v| v != 0)
}

impl Skating {
    pub fn read() -> Skating {
        let board = settings::text("skate.board").filter(|m| !m.is_empty());
        Skating {
            enabled: toggle("skate.enabled", true),
            board,
            button: pick("skate.ride_button", &RIDE_BUTTONS),
            key: pick("skate.ride_key", &RIDE_KEYS),
            trick_display: toggle("skate.trick_display", true),
            volume: settings::get("skate.volume").unwrap_or(10).clamp(0, 10) as f32 / 10.,
            trick_hits: toggle("skate.trick_hits", true),
            bail_on_hit: toggle("skate.bail_on_hit", true),
        }
    }

    /// The ride button or key went down this tick.
    pub fn ride_pressed(&self) -> bool {
        button_pressed(self.button) || key_pressed(self.key)
    }

    /// The ride button's and key's names, for the screen.
    pub fn ride_names(&self) -> (&'static str, &'static str) {
        (button_name(self.button), key_name(self.key))
    }
}

impl Mw2 {
    pub fn read() -> Mw2 {
        Mw2 {
            enabled: toggle("mw2.enabled", false),
            button: pick("mw2.button", &MW2_BUTTONS),
            key: pick("mw2.key", &MW2_KEYS),
            fov: settings::get("mw2.fov").unwrap_or(65),
            sensitivity: settings::get("mw2.sensitivity").unwrap_or(5),
            invert: toggle("mw2.invert", false),
            hold_to_aim: settings::get("mw2.aim").unwrap_or(0) == 0,
            hud: toggle("mw2.hud", true),
            hit_markers: toggle("mw2.hit_markers", true),
            volume: settings::get("mw2.volume").unwrap_or(10).clamp(0, 10) as f32 / 10.,
            callouts: toggle("mw2.callouts", false),
            attachment: settings::get("mw2.attachment").unwrap_or(0).max(0) as usize,
            sora_arms: settings::get("mw2.hands").unwrap_or(0) == 0,
        }
    }

    pub fn pressed(&self) -> bool {
        button_pressed(self.button) || key_pressed(self.key)
    }
}

pub fn button_name(b: Button) -> &'static str {
    match b {
        Button::L3 => "L3",
        Button::R3 => "R3",
        Button::Left => "D-pad Left",
        Button::Right => "D-pad Right",
        _ => "?",
    }
}

pub fn key_name(k: Key) -> &'static str {
    match k {
        Key::J => "J",
        Key::K => "K",
        Key::G => "G",
        Key::T => "T",
        Key::V => "V",
        Key::B => "B",
        Key::M => "M",
        _ => "?",
    }
}
