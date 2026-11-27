//! Skate 3's session marker: Place Marker keeps where the board is, Go To
//! Marker brings the skater back there. As in Skate 3, LB + D-pad Down
//! places and LB + D-pad Up goes; Back (or Tab) opens the session marker
//! menu, which pauses the ride while it is open.

use kh2mod::input::{Button, Key, button_down, button_pressed, key_pressed};
use kh2mod::{Color, hud};
use skate_sim::{Marker, Sim};

/// What the player asked for this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Place,
    GoTo,
}

/// The menu's rows.
const ROWS: [&str; 3] = ["Place Marker", "Go To Marker", "Back to Skating"];

/// The session marker and its menu.
#[derive(Default)]
pub struct Session {
    marker: Option<Marker>,
    /// The menu's highlighted row while it is open.
    menu: Option<usize>,
    /// A line under the menu, or over the HUD when it is shut, and its
    /// ticks left.
    line: Option<(&'static str, u32)>,
}

impl Session {
    /// A new ride (another place): no marker.
    pub fn clear(&mut self) {
        *self = Session::default();
    }

    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// Reads this tick's input: the shortcuts while riding, the menu while
    /// it is open. Returns what to do to the sim.
    pub fn input(&mut self) -> Option<Ask> {
        let toggle = button_pressed(Button::Select) || key_pressed(Key::Tab);
        let Some(row) = self.menu else {
            if toggle {
                self.menu = Some(0);
                return None;
            }
            // LB + D-pad, as on the Xbox 360 (keyboard: 1 and 2).
            let lb = button_down(Button::L1);
            if (lb && button_pressed(Button::Down)) || key_pressed(Key::Digit1) {
                return Some(Ask::Place);
            }
            if (lb && button_pressed(Button::Up)) || key_pressed(Key::Digit2) {
                return Some(Ask::GoTo);
            }
            return None;
        };
        let back = toggle || button_pressed(Button::East) || key_pressed(Key::Backspace);
        if back {
            self.menu = None;
            return None;
        }
        let up = button_pressed(Button::Up) || key_pressed(Key::Up) || key_pressed(Key::W);
        let down = button_pressed(Button::Down) || key_pressed(Key::Down) || key_pressed(Key::S);
        let mut row = row;
        if up {
            row = (row + ROWS.len() - 1) % ROWS.len();
        }
        if down {
            row = (row + 1) % ROWS.len();
        }
        self.menu = Some(row);
        let choose =
            button_pressed(Button::South) || key_pressed(Key::Enter) || key_pressed(Key::Space);
        if !choose {
            return None;
        }
        self.menu = None;
        match row {
            0 => Some(Ask::Place),
            1 => Some(Ask::GoTo),
            _ => None,
        }
    }

    /// Does what was asked to the sim.
    pub fn apply(&mut self, ask: Ask, sim: &mut Sim) {
        let line = match ask {
            Ask::Place => match sim.marker() {
                Some(m) => {
                    self.marker = Some(m);
                    "Marker placed"
                }
                None => "Can't place a marker here",
            },
            Ask::GoTo => match self.marker {
                Some(m) => match sim.go_to(m) {
                    Ok(()) => "Back to the marker",
                    Err(_) => "Can't go to the marker right now",
                },
                None => "No marker placed yet",
            },
        };
        self.line = Some((line, 120));
    }

    /// The menu (while open) and the last line.
    pub fn draw(&mut self) {
        if let Some(row) = self.menu {
            let (x, y, w) = (880., 250., 300.);
            let h = 70. + ROWS.len() as f32 * 44.;
            hud::rect(x, y, w, h, Color(10, 14, 22, 215));
            hud::rect(x, y, w, 4., Color(250, 190, 40, 255));
            hud::text_with(
                x + 20.,
                y + 18.,
                22.,
                Color::WHITE,
                0.,
                hud::Face::Heading,
                "SESSION MARKER",
            );
            for (i, text) in ROWS.iter().enumerate() {
                let ry = y + 60. + i as f32 * 44.;
                let unavailable = i == 1 && self.marker.is_none();
                if i == row {
                    hud::rect(x + 10., ry - 6., w - 20., 38., Color(250, 190, 40, 230));
                }
                let color = match (i == row, unavailable) {
                    (true, _) => Color(10, 14, 22, 255),
                    (false, true) => Color(255, 255, 255, 110),
                    (false, false) => Color::WHITE,
                };
                hud::text_with(x + 24., ry, 20., color, 0., hud::Face::Bold, text);
            }
            hud::text_with(
                x + w / 2.,
                y + h + 10.,
                15.,
                Color(255, 255, 255, 190),
                0.5,
                hud::Face::Body,
                "A / Enter choose, B / Back close",
            );
        }
        if let Some((text, left)) = &mut self.line {
            hud::text_with(640., 120., 24., Color::WHITE, 0.5, hud::Face::Bold, text);
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.line = None;
            }
        }
    }
}
