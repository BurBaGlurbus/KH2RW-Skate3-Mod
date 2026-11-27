//! Embedding entry point for a host Bevy app that does not use skate-game's
//! plugins. This is glue only: it loads the same prepared files skate-game
//! reads and runs one fixed step in skate-game's FixedUpdate order
//! (input publish -> `controls::sample` -> `physics::advance`).
use crate::{
    camera::{CameraAngleSettings, CameraRuntime},
    difficulty::Difficulty,
    graph_runtime::StockGraphs,
    input::{
        ControllerInput, PublishedTickInput,
        platform::{DeviceError, DevicePacket, SUBTYPE_GAMEPAD},
    },
    physics::{GamePhysics, PlayerControls, SkaterRuntime, ground::Terrain},
};
use bevy::prelude::*;
pub use skate_core::input::xbox::XboxState;
use skate_core::physics::{board::BodyId, drive_frames::RetailAffineTransform};
pub use skate_core::player::state::PhysicalStateId;
use std::path::Path;

/// Which collision world to build when no `.skate` map is loaded.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SimTerrain {
    /// skate-game's no-map world: the authored test course with its rails.
    #[default]
    Course,
    /// The authored 100 m flat comparison floor (skate-game test terrain), no rails.
    Flat,
    /// The host's own collision triangles (metres, Y up), a wheel-ground
    /// spawn point and heading (radians about Y), no rails.
    Host {
        triangles: Vec<[[f32; 3]; 3]>,
        spawn: [f32; 3],
        heading: f32,
    },
}

/// The single skater's complete simulation state.
pub struct Sim {
    pub(crate) physics: GamePhysics,
    pub(crate) skater: SkaterRuntime,
    pub(crate) controls: PlayerControls,
    pub(crate) graphs: StockGraphs,
    pub(crate) camera: CameraRuntime,
    pub(crate) camera_angle: CameraAngleSettings,
    pub(crate) controller: ControllerInput,
    pub(crate) published: PublishedTickInput,
    packet_number: u32,
    last_state: Option<XboxState>,
    /// The animation's audible events latched during the last step and the step's seconds, as
    /// skate-game's `game_audio::skate_events::observe` takes them after every physics step
    /// (`host_audio::SkaterAudio::tick` reads them).
    pub(crate) audio_events: crate::physics::AudioEvents,
    pub(crate) audio_step: f32,
}

/// A place to come back to (Skate 3's session marker): the board's frame when it was placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// Teleport target rows: right, up, at, translation (native Y-up metres).
    target: [[f32; 4]; 4],
}

impl Marker {
    /// Where the board was (native Y-up metres).
    pub fn position(&self) -> Vec3 {
        Vec3::new(self.target[3][0], self.target[3][1], self.target[3][2])
    }
}

/// One bone of the published skater pose.
#[derive(Clone, Copy, Debug)]
pub struct BonePose {
    /// Model space: relative to [`Sim::skater_root`], native Y-up axes.
    pub model: Mat4,
    /// Relative to the parent bone's `model` (equal to `model` for roots).
    pub local: Mat4,
}

impl Sim {
    /// skate-game's startup with no map, the saved difficulty
    /// (`settings/difficulty.json` beside `asset_root`, default Easy) and the
    /// test course. `asset_root` is the prepared `private/stock/...` root
    /// skate-game's `--asset-root` / setup points at.
    pub fn load(asset_root: &Path) -> Result<Sim, String> {
        Self::load_with(
            asset_root,
            SimTerrain::Course,
            Difficulty::load(asset_root)?,
        )
    }

    /// As [`Sim::load`], choosing the no-map terrain and difficulty.
    pub fn load_with(
        asset_root: &Path,
        terrain: SimTerrain,
        difficulty: Difficulty,
    ) -> Result<Sim, String> {
        skate_data::input_config::StockGameplayConfig::load(asset_root)
            .map_err(|e| e.to_string())?;
        // The skater model is the host's, so only the graph paths are read
        // (GameAssets::load would also require private/skater.glb).
        let manifest_path = asset_root.join("private/game.json");
        let manifest_text = skate_vfs::read_to_string(&manifest_path)
            .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
        let manifest = skate_data::GameAssets::parse(&manifest_text).map_err(|e| e.to_string())?;
        let graphs = StockGraphs::load(asset_root, &manifest)?;
        let physics = match terrain {
            SimTerrain::Course => GamePhysics::load_with_difficulty(asset_root, None, difficulty)?,
            SimTerrain::Flat => {
                let mut physics = GamePhysics::load_with_terrain(asset_root, Terrain::Flat)?;
                physics.set_difficulty(difficulty);
                physics
            }
            SimTerrain::Host {
                triangles,
                spawn,
                heading,
            } => {
                let v = |p: [f32; 3]| skate_core::math::Vector3::new(p[0], p[1], p[2]);
                let triangles: Vec<_> = triangles.iter().map(|t| t.map(v)).collect();
                GamePhysics::load_host(asset_root, &triangles, v(spawn), heading, difficulty)?
            }
        };
        let skater = SkaterRuntime::load(asset_root, &graphs, &physics, difficulty.profile_key())?;
        let controls = PlayerControls::load(asset_root)?;
        let camera = CameraRuntime::load(asset_root)?;
        let camera_angle = CameraAngleSettings::load(asset_root);
        Ok(Sim {
            physics,
            skater,
            controls,
            graphs,
            camera,
            camera_angle,
            controller: ControllerInput::default(),
            published: PublishedTickInput::default(),
            packet_number: 0,
            last_state: None,
            audio_events: Default::default(),
            audio_step: 0.0,
        })
    }

    /// One fixed step. `pad` is controller slot 0 in XInput convention (see
    /// `input::platform` for the button bits and SDL conversions); `None`
    /// means no controller is connected. With `input_available == false` the
    /// slot is reported disconnected regardless of `pad`.
    ///
    /// Order matches skate-game: PreUpdate (camera-angle sync, device
    /// collection), then FixedUpdate Input -> Controls -> Physics.
    pub fn tick(&mut self, pad: Option<XboxState>, input_available: bool) -> Result<(), String> {
        if self.physics.failed {
            return Err(format!(
                "Simulation stopped after a failed tick {}",
                self.physics.ticks
            ));
        }
        crate::camera::angle::sync_values(&self.camera_angle, &mut self.camera);
        let pad = pad.filter(|_| input_available);
        // XInput dwPacketNumber semantics: advances only when the state changes.
        if let Some(state) = pad
            && self.last_state != Some(state)
        {
            self.packet_number = self.packet_number.wrapping_add(1);
        }
        self.last_state = pad;
        let number = self.packet_number;
        self.controller
            .collect(std::array::from_fn(|slot| match (slot, pad) {
                (0, Some(state)) => Ok(DevicePacket {
                    number,
                    state,
                    subtype: SUBTYPE_GAMEPAD,
                }),
                _ => Err(DeviceError::Disconnected),
            }));
        crate::input::publish_actions(&mut self.controller, &mut self.published, &self.camera);
        crate::physics::sample_controls(
            &self.published,
            &self.physics,
            &self.skater,
            &self.camera,
            &mut self.controls,
        )?;
        // `Time<Fixed>`'s delta during this step (the native clock's period as it stood).
        self.audio_step = self.physics.period().as_secs_f32();
        let result = crate::physics::advance(
            &mut self.physics,
            &mut self.skater,
            &mut self.controls,
            &self.graphs,
            &self.published,
            &mut self.camera,
        );
        // Animation events latched during the step (physics never reads these): taken once per
        // step, as skate-game's audio `observe` does after the physics set.
        self.audio_events = std::mem::take(&mut self.skater.animation_input.audio);
        result
    }

    /// Current fixed-step period. The native clock can change it (camera
    /// slow-motion requests); skate-game copies it to `Time<Fixed>` each tick.
    pub fn period(&self) -> std::time::Duration {
        self.physics.period()
    }

    pub fn ticks(&self) -> u64 {
        self.physics.ticks
    }

    pub fn failed(&self) -> bool {
        self.physics.failed
    }

    pub fn state(&self) -> PhysicalStateId {
        self.skater.player_state.current()
    }

    /// Board deck rigid-body frame in world space (native Y-up metres).
    pub fn deck_transform(&self) -> Transform {
        affine(self.physics.board.part_transforms()[BodyId::Deck.index()])
    }

    /// The board's seven rigid bodies in world space (native Y-up metres), in
    /// [`BodyId::ORDER`]: four wheels, two trucks, the deck.
    pub fn board_parts(&self) -> [Transform; 7] {
        self.physics.board.part_transforms().map(affine)
    }

    /// How many tricks the scoring has announced (as the trick display
    /// shows them) since the sim loaded; it counts up by one per new trick.
    pub fn tricks(&self) -> u32 {
        self.skater.scoring.trick_seq
    }

    /// Skater animation root (`animation_to_world`), what skate-game puts on
    /// its `PlayerRoot` entity.
    pub fn skater_root(&self) -> Transform {
        Transform::from_matrix(crate::animation::native_matrix(
            self.skater.animated_skeleton.roots.animation_to_world,
        ))
    }

    /// Stock rig bone names, indexed like [`Sim::pose`].
    pub fn bone_names(&self) -> &[String] {
        &self.skater.animation.evaluator.frames.bone_names
    }

    /// Stock rig parents (`-1` for a root), indexed like [`Sim::pose`].
    pub fn bone_parents(&self) -> &[i32] {
        &self.skater.animation.evaluator.frames.parents
    }

    /// Increments whenever the physical pose is republished.
    pub fn pose_generation(&self) -> u64 {
        self.skater.pose_generation
    }

    /// The completed physical pose (`render_pose`). Apply
    /// [`crate::animation::render_basis`] per bone for skate-game's GLB skin.
    pub fn pose(&self) -> Vec<BonePose> {
        let model: Vec<Mat4> = self
            .skater
            .render_pose
            .iter()
            .copied()
            .map(crate::animation::native_matrix)
            .collect();
        let parents = self.bone_parents();
        model
            .iter()
            .enumerate()
            .map(|(i, &m)| {
                let parent = parents
                    .get(i)
                    .and_then(|&p| usize::try_from(p).ok())
                    .and_then(|p| model.get(p));
                BonePose {
                    model: m,
                    local: parent.map_or(m, |p| p.inverse() * m),
                }
            })
            .collect()
    }

    /// Gameplay camera transform (Bevy convention, looks along -Z) and
    /// vertical field of view in radians, once the camera has a frame.
    pub fn camera(&self) -> Option<(Transform, f32)> {
        self.camera.presentation_frame().map(|frame| {
            (
                crate::presentation::camera_transform(frame),
                frame.field_of_view_degrees.to_radians(),
            )
        })
    }

    /// Moves the ride onto new host collision (metres, Y up) at a wheel-ground `spawn` point
    /// facing `heading`, as [`Sim::load_with`] with [`SimTerrain::Host`] would start it, but
    /// keeping everything else loaded: the next [`Sim::tick`] teleports the skater there
    /// (on the board, reset).
    pub fn relocate(
        &mut self,
        triangles: &[[[f32; 3]; 3]],
        spawn: [f32; 3],
        heading: f32,
    ) -> Result<(), String> {
        let v = |p: [f32; 3]| skate_core::math::Vector3::new(p[0], p[1], p[2]);
        let triangles: Vec<_> = triangles.iter().map(|t| t.map(v)).collect();
        self.physics.set_host_world(&triangles)?;
        let target = self.physics.host_spawn(v(spawn), heading);
        self.skater.travel_to(target)
    }

    /// Skate 3's session marker, Place Marker: the board's frame now, while it rolls on the
    /// ground (None in the air, grinding, off the board or bailing: retail's marker error).
    pub fn marker(&self) -> Option<Marker> {
        use PhysicalStateId as S;
        if !matches!(
            self.state(),
            S::PhysicsGround | S::SlideGround | S::RevertGround | S::GroundAnimation
        ) {
            return None;
        }
        let deck = self.physics.board.part_transforms()[BodyId::Deck.index()];
        let mut target = [[0.0; 4]; 4];
        for (row, column) in target[..3].iter_mut().zip(deck.basis.columns) {
            row[..3].copy_from_slice(&column);
        }
        let p = deck.translation;
        target[3] = [p.x, p.y, p.z, 0.0];
        Some(Marker { target })
    }

    /// Go To Marker: the next [`Sim::tick`] teleports the skater, on the board, to `marker`.
    pub fn go_to(&mut self, marker: Marker) -> Result<(), String> {
        self.skater.travel_to(marker.target)
    }

    /// The skater was hit (by the host's world: an enemy's blow): on the board, the next
    /// [`Sim::tick`] wipes him out as a too-hard collision does. Off the board or already
    /// bailing, nothing changes.
    pub fn knock_down(&mut self) {
        self.skater.knock_down = true;
    }

    /// The camera's aspect ratio input (skate-game sets it from the window).
    pub fn set_camera_aspect_ratio(&mut self, ratio: f32) {
        if ratio.is_finite() && ratio > 0. {
            self.camera.set_aspect_ratio(ratio);
        }
    }
}

fn affine(t: RetailAffineTransform) -> Transform {
    let basis = Mat3::from_cols_array_2d(&t.basis.columns);
    Transform {
        translation: Vec3::new(t.translation.x, t.translation.y, t.translation.z),
        rotation: Quat::from_mat3(&basis).normalize(),
        ..default()
    }
}
