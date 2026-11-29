//! Sora's own arms on MW2's rifle: his arm, hand and finger bones posed
//! from where MW2's hand animation puts its own (the rest of his body is
//! not drawn in first person).
//!
//! MW2's joints (the view model's, in Sora's root space) give directions:
//! each of Sora's arm and finger bones is turned from its bind direction
//! onto the direction of MW2's matching bone, keeping Sora's own lengths.
//! His hand takes MW2's hand's whole turn (from the wrist, the middle, the
//! index and the little finger's knuckles) and sits with its middle knuckle
//! on MW2's, so his palm is on the grip where MW2's is; his forearm and
//! upper arm run back from there along MW2's.
//!
//! Sora's bones are a reading of P_EX100's bind skeleton (a T-pose facing
//! +Z, his left side on +X, palms down), not named data: with another
//! skeleton (`fits` fails) his arms are not shown.

use bevy::math::{Mat4, Quat, Vec3};

/// One side: Sora's bones and MW2's bone-name ending.
struct Side {
    /// Upper arm, forearm, hand.
    arm: [usize; 3],
    /// Each finger's three bones (thumb, index, middle, ring, little).
    fingers: [[usize; 3]; 5],
    /// MW2's ending for the side: Sora's left is MW2's `le`.
    mw2: &'static str,
}

const LEFT: Side = Side {
    arm: [78, 79, 80],
    fingers: [
        [88, 91, 92],
        [94, 95, 96],
        [98, 99, 100],
        [102, 103, 104],
        [106, 107, 108],
    ],
    mw2: "le",
};
/// The right side's bones are the left's, 92 on.
const RIGHT_OFFSET: usize = 92;
const FINGERS: [&str; 5] = ["thumb", "index", "mid", "ring", "pinky"];
/// The bones the bind check reads, and the most a pose needs.
const BONES: usize = 208;
/// How much thicker MW2's gloved palm is than Sora's, bone to skin.
const GLOVE: f32 = 1.5;

fn position(m: &Mat4) -> Vec3 {
    m.w_axis.truncate()
}

/// Whether this is the skeleton the bone choices were read from: enough
/// bones, in parent-first order, the left arm out along +X and the right
/// along -X.
pub fn fits(bind: &[Mat4], parents: &[i32]) -> bool {
    if bind.len() < BONES || bind.len() != parents.len() {
        return false;
    }
    if parents.iter().enumerate().any(|(i, &p)| p >= i as i32) {
        return false;
    }
    let x = |b: usize| position(&bind[b]).x;
    let [upper, fore, hand] = LEFT.arm;
    x(upper) > 5.
        && x(fore) > x(upper) + 10.
        && x(hand) > x(fore) + 10.
        && x(hand + RIGHT_OFFSET) < -x(fore)
}

/// A turn that takes a hand's bind frame to its frame now: frames from the
/// wrist, the middle knuckle (along the hand) and the index and little
/// knuckles (across it).
fn frame(wrist: Vec3, middle: Vec3, index: Vec3, little: Vec3) -> Option<Quat> {
    let along = (middle - wrist).try_normalize()?;
    let across = index - little;
    let across = (across - along * across.dot(along)).try_normalize()?;
    let normal = across.cross(along);
    Some(Quat::from_mat3(&bevy::math::Mat3::from_cols(
        along, normal, across,
    )))
}

/// Sora's bone matrices (his root's space) with his arms on MW2's joints
/// (`joint`: an MW2 bone's place in his root's space), every other bone
/// shrunk away. None when a joint is missing.
pub fn pose(
    bind: &[Mat4],
    parents: &[i32],
    joint: &dyn Fn(&str) -> Option<Vec3>,
) -> Option<Vec<[f32; 16]>> {
    // What each bone's bind geometry is moved by; None: not drawn.
    let mut moved: Vec<Option<Mat4>> = vec![None; bind.len()];
    let mut shoulders = [Vec3::ZERO; 2];
    for (s, shoulder) in shoulders.iter_mut().enumerate() {
        let off = if s == 0 { 0 } else { RIGHT_OFFSET };
        let end = if s == 0 { LEFT.mw2 } else { "ri" };
        let at = |b: usize| position(&bind[b + off]);
        let mw = |name: &str| joint(&format!("j_{name}_{end}"));
        let knuckle = |finger: &str, k: usize| joint(&format!("j_{finger}_{end}_{k}"));
        let [upper, fore, hand] = LEFT.arm;
        let [_, index, middle, _, little] = LEFT.fingers;
        // The hand's turn, and its place: middle knuckle on MW2's.
        let bind_frame = frame(at(hand), at(middle[0]), at(index[0]), at(little[0]))?;
        let now_frame = frame(
            mw("wrist")?,
            knuckle("mid", 0)?,
            knuckle("index", 0)?,
            knuckle("pinky", 0)?,
        )?;
        let turn = (now_frame * bind_frame.inverse()).normalize();
        // MW2's gloved hand is thicker than Sora's: his sits out from what
        // it holds by the difference, toward the back of the hand.
        let back = now_frame * Vec3::Y * if s == 0 { GLOVE } else { -GLOVE };
        let wrist = knuckle("mid", 0)? - turn * (at(middle[0]) - at(hand)) + back;
        let hand_moved = Mat4::from_translation(wrist)
            * Mat4::from_quat(turn)
            * Mat4::from_translation(-at(hand));
        // The forearm and upper arm back from the wrist along MW2's, each
        // carrying the hand's twist.
        let fore_dir = (mw("wrist")? - mw("elbow")?).try_normalize()?;
        let upper_dir = (mw("elbow")? - mw("shoulder")?).try_normalize()?;
        let fore_bind = at(hand) - at(fore);
        let upper_bind = at(fore) - at(upper);
        let fore_turn =
            (Quat::from_rotation_arc((turn * fore_bind).normalize(), fore_dir) * turn).normalize();
        let elbow = wrist - fore_dir * fore_bind.length();
        let upper_turn = (Quat::from_rotation_arc((fore_turn * upper_bind).normalize(), upper_dir)
            * fore_turn)
            .normalize();
        *shoulder = elbow - upper_dir * upper_bind.length();
        moved[fore + off] = Some(
            Mat4::from_translation(elbow)
                * Mat4::from_quat(fore_turn)
                * Mat4::from_translation(-at(fore)),
        );
        moved[upper + off] = Some(
            Mat4::from_translation(*shoulder)
                * Mat4::from_quat(upper_turn)
                * Mat4::from_translation(-at(upper)),
        );
        moved[hand + off] = Some(hand_moved);
        // The fingers: each bone from its parent's place, turned onto MW2's
        // bone (MW2's joint 0 is the knuckle, as Sora's first bone; the
        // last bone bends on as the one before it bends).
        for (bones, name) in LEFT.fingers.iter().zip(FINGERS) {
            let (k0, k1, k2) = (knuckle(name, 0)?, knuckle(name, 1)?, knuckle(name, 2)?);
            let (d0, d1) = ((k1 - k0).try_normalize()?, (k2 - k1).try_normalize()?);
            let d2 = (Quat::from_rotation_arc(d0, d1) * d1).normalize();
            let bind_dirs = [
                at(bones[1]) - at(bones[0]),
                at(bones[2]) - at(bones[1]),
                at(bones[2]) - at(bones[1]),
            ];
            let mut parent = hand_moved;
            for ((bone, bind_dir), target) in bones.iter().zip(bind_dirs).zip([d0, d1, d2]) {
                let carried = parent.to_scale_rotation_translation().1;
                let bend =
                    Quat::from_rotation_arc((carried * bind_dir).normalize_or_zero(), target);
                let here = parent.transform_point3(at(*bone));
                let m = Mat4::from_translation(here)
                    * Mat4::from_quat((bend * carried).normalize())
                    * Mat4::from_translation(-at(*bone));
                moved[bone + off] = Some(m);
                // Bones that sit on this one above it (a joint's second
                // bone) turn with it.
                let mut up = parents[bone + off];
                while let Ok(u) = usize::try_from(up)
                    && u != hand + off
                    && position(&bind[u]).distance(position(&bind[bone + off])) < 1e-2
                {
                    moved[u] = Some(m);
                    up = parents[u];
                }
                parent = m;
            }
        }
    }
    // Every other bone under an arm goes with its parent; the rest of the
    // body shrinks to a point at a shoulder (what it shares with an arm's
    // skin is drawn in toward there).
    let tiny = Mat4::from_scale(Vec3::splat(1e-4));
    let mut out = Vec::with_capacity(bind.len());
    for (i, b) in bind.iter().enumerate() {
        if moved[i].is_none()
            && let Some(p) = usize::try_from(parents[i]).ok().and_then(|p| moved[p])
        {
            moved[i] = Some(p);
        }
        out.push(match moved[i] {
            Some(m) => (m * *b).to_cols_array(),
            None => {
                let side = if position(b).x >= 0. { 0 } else { 1 };
                (Mat4::from_translation(shoulders[side]) * tiny).to_cols_array()
            }
        });
    }
    Some(out)
}
