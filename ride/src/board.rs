//! Sora's Keyblade (the game's own model of the one he has drawn) laid flat
//! on Skate 3's board as the board he rides, and the board and rider as an
//! attack on the room's enemies while they trick.

use bevy::math::{Mat4, Vec3};
use kh2mod::{attack, model, player};
use skate_sim::{PhysicalStateId, Sim};

/// Kingdom Key, when the game names no Keyblade.
const KINGDOM_KEY: &str = "W_EX010";
/// Field units per Skate 3 metre.
const UNITS: f32 = 100.;

/// Kingdom Key's bind-pose bounds (field units) until the game gives the
/// drawn Keyblade's own. Grip to tip runs along +Z, the flat side faces Y,
/// the teeth point to -X.
const BOUNDS: (Vec3, Vec3) = (
    Vec3::new(-74.82, 103.72, -58.90),
    Vec3::new(-44.65, 112.28, 75.38),
);

/// The top of Skate 3's deck above its body's centre (metres): where the
/// rider's feet stand, so the Keyblade's flat top goes there.
const DECK_TOP: f32 = 0.009;
/// The Keyblade's size on the board: as Sora holds it.
const SCALE: f32 = 1.;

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
    /// The Keyblade drawn as the board (Sora's own, read each ride).
    model: String,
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
            model: KINGDOM_KEY.into(),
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
    /// Also reads which Keyblade Sora has drawn (his form may change it).
    /// `chosen`: the Keyblade picked on the Skating page (None: the drawn one).
    pub fn start(&mut self, sim: &Sim, chosen: Option<&str>) {
        self.pick_model(chosen);
        self.tricks = sim.tricks();
        self.since_trick = u32::MAX;
        self.striking = false;
    }

    /// Before a ride, in the field: asks the game for the Keyblade drawn now,
    /// so it has loaded by the time Sora gets on (the game loads a model
    /// beside the field the first time it is asked for).
    pub fn warm(&mut self, chosen: Option<&str>) {
        self.pick_model(chosen);
        if self.measured || self.no_model {
            return;
        }
        self.measure();
    }

    fn pick_model(&mut self, chosen: Option<&str>) {
        let name = match chosen {
            Some(name) => name.to_owned(),
            None => player::weapon_model().unwrap_or_else(|| KINGDOM_KEY.into()),
        };
        if name != self.model {
            self.model = name;
            self.bounds = BOUNDS;
            self.measured = false;
            self.no_model = false;
        }
    }

    /// The game's bounds of the model, once it has loaded.
    fn measure(&mut self) {
        match model::bounds(&self.model) {
            Ok(Some((min, max))) => {
                self.bounds = (Vec3::from_array(min), Vec3::from_array(max));
                self.measured = true;
            }
            Ok(None) => {}
            Err(e) => self.refused(e),
        }
    }

    /// Draws the Keyblade on Skate 3's board (each tick, or it is hidden).
    pub fn draw(&mut self, sim: &Sim) {
        if self.no_model {
            return;
        }
        if !self.measured {
            self.measure();
            if self.no_model {
                return;
            }
        }
        if let Err(e) = model::show(&self.model, &self.transform(sim).to_cols_array()) {
            self.refused(e);
        }
    }

    fn refused(&mut self, e: kh2mod::Error) {
        kh2mod::log::warn(&format!(
            "The Keyblade board ({}) cannot be drawn: {e}",
            self.model
        ));
        self.no_model = true;
    }

    /// The Keyblade's place: lying flat along the board (tip at the nose),
    /// centred on the deck, its top where the rider's feet stand.
    fn transform(&self, sim: &Sim) -> Mat4 {
        let (min, max) = self.bounds;
        let top_centre = Vec3::new((min.x + max.x) / 2., max.y, (min.z + max.z) / 2.);
        let deck = sim.deck_transform();
        Mat4::from_translation(deck.translation * UNITS)
            * Mat4::from_quat(deck.rotation)
            * Mat4::from_translation(Vec3::new(0., DECK_TOP * UNITS, 0.))
            * Mat4::from_scale(Vec3::splat(SCALE))
            * Mat4::from_translation(-top_centre)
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
