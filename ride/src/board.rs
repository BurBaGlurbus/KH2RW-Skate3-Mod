//! KH2's own skateboard (the game's `F_TT010` model) drawn on Skate 3's
//! board, and the board and rider as an attack on the room's enemies while
//! they trick.

use bevy::math::{Mat4, Vec3};
use kh2mod::{attack, model};
use skate_sim::{PhysicalStateId, Sim};

/// Twilight Town's skateboard.
const MODEL: &str = "F_TT010";
/// Field units per Skate 3 metre.
const UNITS: f32 = 100.;

/// The model's bind-pose bounds (field units) until the game gives its own:
/// width along X, up +Y from the bottom of the wheels at 0, length along Z.
const BOUNDS: (Vec3, Vec3) = (Vec3::new(-28.7, 0., -59.9), Vec3::new(28.7, 17.55, 59.9));

/// Skate 3's board, in its deck's frame (metres; X across, Y up, Z along
/// the board, nose at +Z, the deck body's centre at 0): what KH2's board is
/// stretched over, so that the rider's feet stand on its deck and its wheels
/// roll where Skate 3's do.
/// The bottom of the wheels (the deck rides 0.0874 above a flat floor).
const WHEELS_BOTTOM: f32 = -0.0874;
/// The deck's top above the bottom of the wheels.
const DECK_TOP: f32 = 0.096;
/// Length nose to tail.
const LENGTH: f32 = 0.82;
/// Across the outer faces of the wheels (axles 0.19 apart).
const WIDTH: f32 = 0.23;

/// Ticks after a trick is announced that the board still strikes (a flip
/// or a manual that ends back on the ground).
const AFTER_TRICK: u32 = 20;
/// Reach of the two attack spheres (field units): around the board, and
/// around the rider's body.
const BOARD_REACH: f32 = 60.;
const BODY_REACH: f32 = 70.;
/// The body sphere's height above the rider's root.
const BODY_HEIGHT: f32 = 100.;

pub struct Board {
    /// The model's bounds (the game's own once it has loaded the model).
    bounds: (Vec3, Vec3),
    measured: bool,
    /// The game refused the model or the attacks (logged once).
    no_model: bool,
    no_attack: bool,
    /// The scoring's trick count last tick, and the ticks since it moved.
    tricks: u32,
    since_trick: u32,
    /// The attack the board is making (a new number per trick, or per
    /// stretch in the air or on a rail): each strikes an enemy once.
    strike: u32,
    striking: bool,
}

impl Default for Board {
    fn default() -> Board {
        Board {
            bounds: BOUNDS,
            measured: false,
            no_model: false,
            no_attack: false,
            tricks: 0,
            since_trick: u32::MAX,
            strike: 0,
            striking: false,
        }
    }
}

/// States where the skater is doing a trick (in the air, on a rail or
/// ledge, planting).
fn tricking(state: PhysicalStateId) -> bool {
    use PhysicalStateId as S;
    matches!(
        state,
        S::PhysicsAir
            | S::KnownAir
            | S::PhysicsAirSecondary
            | S::GrindBoardslide
            | S::GrindFiftyFifty
            | S::GrindTipslide
            | S::GrindFiveO
            | S::GrindBackslash
            | S::GrindDarkslide
            | S::HandPlant
            | S::FootPlant
            | S::Boneless
    )
}

/// On the board (not bailing, not walking).
fn on_board(state: PhysicalStateId) -> bool {
    use PhysicalStateId as S;
    tricking(state)
        || matches!(
            state,
            S::PhysicsGround
                | S::SlideGround
                | S::RevertGround
                | S::GroundAnimation
                | S::LandingOnDeck
        )
}

impl Board {
    /// A new ride: the trick count goes on from the sim's.
    pub fn start(&mut self, sim: &Sim) {
        self.tricks = sim.tricks();
        self.since_trick = u32::MAX;
        self.striking = false;
    }

    /// Draws KH2's board on Skate 3's (each tick, or it is hidden).
    pub fn draw(&mut self, sim: &Sim) {
        if self.no_model {
            return;
        }
        if !self.measured {
            match model::bounds(MODEL) {
                Ok(Some((min, max))) => {
                    self.bounds = (Vec3::from_array(min), Vec3::from_array(max));
                    self.measured = true;
                }
                Ok(None) => {}
                Err(e) => {
                    kh2mod::log::warn(&format!("KH2's skateboard ({MODEL}) cannot be drawn: {e}"));
                    self.no_model = true;
                    return;
                }
            }
        }
        if let Err(e) = model::show(MODEL, &self.transform(sim).to_cols_array()) {
            kh2mod::log::warn(&format!("KH2's skateboard ({MODEL}) cannot be drawn: {e}"));
            self.no_model = true;
        }
    }

    /// The model's place: its bounds fitted to Skate 3's board, on the deck.
    fn transform(&self, sim: &Sim) -> Mat4 {
        let (min, max) = self.bounds;
        let size = (max - min).max(Vec3::splat(1e-3));
        let scale = Vec3::new(WIDTH, DECK_TOP, LENGTH) * UNITS / size;
        // The model's bottom-centre to the origin.
        let centre = Vec3::new((min.x + max.x) / 2., min.y, (min.z + max.z) / 2.);
        let deck = sim.deck_transform();
        Mat4::from_translation(deck.translation * UNITS)
            * Mat4::from_quat(deck.rotation)
            * Mat4::from_translation(Vec3::new(0., WHEELS_BOTTOM * UNITS, 0.))
            * Mat4::from_scale(scale)
            * Mat4::from_translation(-centre)
    }

    /// While the skater tricks, the board and rider strike the enemies they
    /// touch (each trick once per enemy, with Sora's attack).
    pub fn strike(&mut self, sim: &Sim) {
        let tricks = sim.tricks();
        let new_trick = tricks != self.tricks;
        self.tricks = tricks;
        self.since_trick = if new_trick {
            0
        } else {
            self.since_trick.saturating_add(1)
        };
        let state = sim.state();
        let active = on_board(state) && (tricking(state) || self.since_trick < AFTER_TRICK);
        if !active {
            self.striking = false;
            return;
        }
        if new_trick || !self.striking {
            self.strike = self.strike.wrapping_add(1);
        }
        self.striking = true;
        if self.no_attack {
            return;
        }
        // Keys 1..=4096, a new one per trick.
        let key = self.strike % 4096 + 1;
        let deck = sim.deck_transform().translation * UNITS;
        let root = sim.skater_root().translation * UNITS;
        let body = root + Vec3::new(0., BODY_HEIGHT, 0.);
        for (at, reach) in [(deck, BOARD_REACH), (body, BODY_REACH)] {
            if let Err(e) = attack::sphere(key, attack::DEFAULT, at.to_array(), reach) {
                kh2mod::log::warn(&format!("The board cannot hit enemies: {e}"));
                self.no_attack = true;
                return;
            }
        }
    }
}
