//! A skeleton as Bevy entities, and the system that plays animations on it.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::math::Vec3A;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use warhorn_formats::brf::Skeleton;

use crate::costs;
use crate::detail::DetailPlugin;
use crate::library::Part;
use crate::pose::{Clip, Pose, RestPose};

/// The first bone above the waist in `skel_human`. The ones before it are the
/// pelvis and the legs.
pub const SPINE: usize = 7;
/// The bones of a human where the left and the right arm begin.
const SHOULDERS: [usize; 2] = [10, 15];
/// Seconds to go back from what the arms did.
const RELAX: f32 = 0.15;

/// Keeps what all characters with the same skeleton share.
#[derive(Resource, Default)]
pub struct Rigs(HashMap<String, (Arc<RestPose>, Handle<SkinnedMeshInverseBindposes>)>);

/// Bones stay in Warband axes. This turns the whole skeleton into Bevy axes,
/// the same way `to_bevy` does.
fn axes() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2)
}

#[derive(Clone)]
struct Track {
    clip: Clip,
    seconds: f32,
}

/// What someone else plays over the action, such as a blow.
#[derive(Clone)]
pub struct Overlay {
    pub clip: Clip,
    pub seconds: f32,
    /// Whether the legs follow, too.
    pub whole: bool,
}

/// A bone of a skeleton.
#[derive(Component)]
struct Joint {
    animator: Entity,
    index: usize,
}

/// Room for whatever a man or a horse does, also in the saddle and when they
/// fall.
const BODY: Aabb = Aabb {
    center: Vec3A::new(0.0, 1.4, 0.0),
    half_extents: Vec3A::new(2.0, 1.8, 2.0),
};

/// Adds a mesh that is fixed to the entity of a bone.
pub fn fix(commands: &mut Commands, part: Part, joint: Entity) -> Entity {
    let entity = commands.spawn((
        Mesh3d(part.mesh),
        MeshMaterial3d(part.material),
        // The mesh is already in Bevy axes and the bone is not.
        Transform::from_rotation(axes().inverse()),
        ChildOf(joint),
    ));
    entity.id()
}

/// Plays animations on the skeleton it is on.
#[derive(Component)]
pub struct Animator {
    rest: Arc<RestPose>,
    inverse_bindposes: Handle<SkinnedMeshInverseBindposes>,
    /// One entity per bone.
    pub joints: Vec<Entity>,
    /// What the body does all the time, such as riding.
    base: Option<Track>,
    action: Option<Track>,
    /// A pose that is left behind: how long ago, and how long that takes.
    before: Option<(Pose, f32, f32)>,
    overlay: Option<Overlay>,
    /// Turns the upper body to the left and up, in radians.
    pub lean: Vec2,
    /// Turns both arms further to the left, in radians.
    pub arms: f32,
    shown: Option<Pose>,
    pub speed: f32,
    /// Keeps the last pose, which costs nothing.
    pub resting: bool,
}

impl Rigs {
    /// Spawns the bones of a skeleton under `parent`.
    pub fn spawn(
        &mut self,
        commands: &mut Commands,
        poses: &mut Assets<SkinnedMeshInverseBindposes>,
        skeleton: &Skeleton,
        parent: Entity,
    ) -> Animator {
        let (rest, inverse_bindposes) = (self.0.entry(skeleton.name.to_lowercase()))
            .or_insert_with(|| {
                let rest = RestPose::new(skeleton);
                let axes = Mat4::from_quat(axes());
                let inverse: Vec<Mat4> =
                    (rest.model.iter().map(|bone| (axes * *bone).inverse())).collect();
                (Arc::new(rest), poses.add(inverse))
            })
            .clone();
        let root = commands
            .spawn((
                Transform::from_rotation(axes()),
                Visibility::default(),
                ChildOf(parent),
            ))
            .id();
        let mut joints: Vec<Entity> = Vec::with_capacity(rest.local.len());
        let bones = rest.local.iter().zip(&rest.parents).enumerate();
        for (index, ((rotation, translation), bone_parent)) in bones {
            let above = bone_parent.map_or(root, |p| joints[p]);
            let transform = Transform::from_translation(*translation).with_rotation(*rotation);
            let joint = Joint {
                animator: parent,
                index,
            };
            joints.push(
                commands
                    .spawn((joint, transform, Visibility::default(), ChildOf(above)))
                    .id(),
            );
        }
        Animator {
            rest,
            inverse_bindposes,
            joints,
            base: None,
            action: None,
            before: None,
            overlay: None,
            lean: Vec2::ZERO,
            arms: 0.0,
            shown: None,
            speed: 1.0,
            resting: false,
        }
    }
}

impl Animator {
    /// Whether an animation was made for this skeleton.
    pub fn fits(&self, clip: &Clip) -> bool {
        clip.bones() == self.joints.len()
    }

    /// Sets what the body does under the actions.
    pub fn set_base(&mut self, clip: Option<Clip>) {
        self.base = clip.map(|clip| Track { clip, seconds: 0.0 });
    }

    /// Starts an action, going over from the current pose.
    pub fn play(&mut self, clip: Clip) {
        self.leave(clip.blend);
        self.action = Some(Track { clip, seconds: 0.0 });
    }

    /// Goes over from the current pose to whatever comes next.
    fn leave(&mut self, seconds: f32) {
        self.before = self.shown.clone().map(|pose| (pose, 0.0, seconds));
    }

    /// Shows a moment of something over the action, or stops that. `begins`
    /// is set when it is not what was shown before.
    pub fn show_over(&mut self, overlay: Option<Overlay>, begins: bool) {
        if begins {
            self.leave(overlay.as_ref().map_or(RELAX, |o| o.clip.blend));
        }
        self.overlay = overlay;
    }

    /// Starts an action somewhere in its middle, going over from the current
    /// pose.
    pub fn play_from(&mut self, clip: Clip, progress: f32) {
        let seconds = clip.duration * progress;
        self.play(clip);
        if let Some(track) = &mut self.action {
            track.seconds = seconds;
        }
    }

    /// Goes over to another kind of step without losing the rhythm: the same
    /// foot stays on the ground.
    pub fn stride(&mut self, clip: Clip) {
        let steps = self
            .action
            .as_ref()
            .filter(|t| t.clip.cyclic && clip.cyclic);
        let progress = steps.map_or(0.0, |t| (t.seconds / t.clip.duration).fract());
        self.play_from(clip, progress);
    }

    /// Jumps to a moment, from 0 for the start of the sequences to 1 for the
    /// end, without a transition.
    pub fn seek(&mut self, progress: f32) {
        self.before = None;
        for track in [&mut self.base, &mut self.action].into_iter().flatten() {
            track.seconds = track.clip.duration * progress;
        }
    }

    /// Seconds since the action ended. `None` while it plays or if it repeats.
    pub fn finished(&self) -> Option<f32> {
        let track = self.action.as_ref()?;
        let over = track.seconds - track.clip.duration;
        (!track.clip.cyclic && over >= 0.0).then_some(over)
    }

    /// Adds a mesh that bends with the skeleton.
    pub fn skin(&self, commands: &mut Commands, part: Part, parent: Entity) -> Entity {
        let entity = commands.spawn((
            Mesh3d(part.mesh),
            MeshMaterial3d(part.material),
            SkinnedMesh {
                inverse_bindposes: self.inverse_bindposes.clone(),
                joints: self.joints.clone(),
            },
            // The bounds of its mesh are those of the rest pose.
            (BODY, NoAutoAabb),
            Transform::default(),
            ChildOf(parent),
        ));
        entity.id()
    }

    /// Adds a mesh that is fixed to one bone.
    pub fn attach(&self, commands: &mut Commands, part: Part, bone: usize) -> Option<Entity> {
        Some(fix(commands, part, *self.joints.get(bone)?))
    }

    fn advance(&mut self, seconds: f32) -> Option<Pose> {
        for track in [&mut self.base, &mut self.action].into_iter().flatten() {
            track.seconds += seconds;
        }
        let pose = |track: &Track| track.clip.pose(track.seconds);
        let mut target = match (&self.base, &self.action) {
            // A rider keeps sitting while the arms do something else.
            (Some(base), Some(action)) if base.clip.is_riding() && !action.clip.is_riding() => {
                pose(base).with_upper_body(&pose(action), SPINE)
            }
            (_, Some(track)) | (Some(track), None) => pose(track),
            (None, None) => return None,
        };
        if let Some(overlay) = &self.overlay {
            let over = overlay.clip.pose(overlay.seconds);
            target = if overlay.whole {
                over
            } else {
                target.with_upper_body(&over, SPINE)
            };
        }
        if self.lean != Vec2::ZERO {
            let turn = Quat::from_rotation_z(self.lean.x) * Quat::from_rotation_x(self.lean.y);
            target.turn_upper_body(SPINE, turn);
        }
        if self.arms != 0.0 {
            let turn = Quat::from_rotation_z(self.arms);
            for shoulder in SHOULDERS {
                target.turn_bone(&self.rest, shoulder, turn);
            }
        }
        if let Some((before, elapsed, length)) = &mut self.before {
            *elapsed += seconds;
            // A blend of no length is over at once.
            if *elapsed < *length {
                target = before.mix(&target, *elapsed / *length);
            } else {
                self.before = None;
            }
        }
        self.shown = Some(target.clone());
        Some(target)
    }
}

pub struct RigPlugin;

impl Plugin for RigPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(DetailPlugin);
        app.init_resource::<Rigs>().add_systems(
            PostUpdate,
            (animate, bend, follow)
                .chain()
                .before(TransformSystems::Propagate),
        );
    }
}

fn animate(time: Res<Time>, mut animators: Query<&mut Animator>) {
    let _whole = costs::span("after/poses");
    animators.par_iter_mut().for_each(|mut animator| {
        if animator.resting {
            return;
        }
        let seconds = time.delta_secs() * animator.speed;
        animator.advance(seconds);
    });
}

fn bend(animators: Query<&Animator>, mut joints: Query<(&Joint, &mut Transform)>) {
    let _whole = costs::span("after/bones");
    joints.par_iter_mut().for_each(|(joint, mut transform)| {
        let Ok(animator) = animators.get(joint.animator) else {
            return;
        };
        let Some(pose) = animator.shown.as_ref().filter(|_| !animator.resting) else {
            return;
        };
        if let Some(rotation) = pose.rotations.get(joint.index) {
            transform.rotation = *rotation;
        }
        if joint.index == 0 {
            let root = animator.rest.local.first().map_or(Vec3::ZERO, |r| r.1);
            transform.translation = root + pose.offset;
        }
    });
}

/// Where the bounds of a body are whose root has been moved by `offset`, in
/// the axes of the skeleton.
fn center_of(offset: Vec3) -> Vec3A {
    let moved = axes() * offset;
    BODY.center + Vec3A::new(moved.x, 0.0, moved.z)
}

/// Takes the bounds of what bends with a skeleton along with the body. Some
/// animations, such as those of a wedding, walk it metres away from where it
/// stands, and it would be taken to be out of sight.
fn follow(
    animators: Query<&Animator>,
    joints: Query<&Joint>,
    mut meshes: Query<(&SkinnedMesh, &mut Aabb), With<NoAutoAabb>>,
) {
    let _whole = costs::span("after/bounds");
    meshes.par_iter_mut().for_each(|(skin, mut bounds)| {
        let root = skin.joints.first().and_then(|j| joints.get(*j).ok());
        let Some(animator) = root.and_then(|j| animators.get(j.animator).ok()) else {
            return;
        };
        let offset = animator.shown.as_ref().map_or(Vec3::ZERO, |p| p.offset);
        let center = center_of(offset);
        // A step is nothing against the size of the box.
        if bounds.center.distance_squared(center) > 0.0625 {
            bounds.center = center;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::brf::{Animation, RotationKey, TranslationKey};
    use warhorn_formats::text::Sequence;

    #[test]
    fn the_bounds_go_with_a_body_that_an_animation_walks_away() {
        let center = center_of(Vec3::new(3.0, -9.0, 0.5));
        assert!(center.distance(Vec3A::new(3.0, BODY.center.y, 9.0)) < 0.001);
    }

    /// Every bone turned by `angle`, with the pelvis lifted by `height`.
    fn clip(angle: f32, height: f32, blend: i64) -> Clip {
        let key = RotationKey {
            frame: 0,
            quaternion: Quat::from_rotation_z(angle).to_array(),
        };
        let animation = Animation {
            name: String::new(),
            bones: vec![vec![key]; SPINE + 1],
            translations: vec![TranslationKey {
                frame: 0,
                offset: [0.0, 0.0, height],
            }],
        };
        let sequence = Sequence {
            duration: 1.0,
            animation: String::new(),
            begin: 0,
            end: 0,
            flags: blend,
            flags2: 0,
            displacement: [0.0; 3],
            ragdoll: 0.0,
        };
        Clip::new(&sequence, Arc::new(animation))
    }

    fn animator() -> Animator {
        Animator {
            rest: Arc::new(RestPose {
                local: Vec::new(),
                parents: Vec::new(),
                model: Vec::new(),
            }),
            inverse_bindposes: Handle::default(),
            joints: Vec::new(),
            base: None,
            action: None,
            before: None,
            overlay: None,
            lean: Vec2::ZERO,
            arms: 0.0,
            shown: None,
            speed: 1.0,
            resting: false,
        }
    }

    fn angle(pose: &Pose, bone: usize) -> f32 {
        pose.rotations[bone].angle_between(Quat::IDENTITY)
    }

    #[test]
    fn actions_blend_into_each_other() {
        let mut animator = animator();
        // Nothing was shown before, so the first action starts at once.
        animator.play(clip(0.0, 0.0, 4));
        assert_eq!(angle(&animator.advance(0.0).unwrap(), 0), 0.0);
        let next = clip(1.0, 0.0, 4);
        let half = next.blend / 2.0;
        animator.play(next);
        assert!((angle(&animator.advance(half).unwrap(), 0) - 0.5).abs() < 1e-2);
        assert!(animator.before.is_some());
        assert!((angle(&animator.advance(half).unwrap(), 0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn riders_stay_in_the_saddle_while_the_arms_act() {
        let mut animator = animator();
        animator.set_base(Some(clip(0.25, 0.8, 1)));
        animator.play(clip(1.0, 0.0, 1));
        let pose = animator.advance(0.0).unwrap();
        assert!((pose.offset.z - 0.8).abs() < 1e-5);
        assert!((angle(&pose, SPINE - 1) - 0.25).abs() < 1e-3);
        // One turn of the hips and one of the spine, seen from the saddle.
        assert!((angle(&pose, SPINE) - 1.75).abs() < 1e-3);
        // A riding action moves the whole body.
        animator.play(clip(0.5, 0.9, 1));
        let pose = animator.advance(0.0).unwrap();
        assert!((angle(&pose, SPINE - 1) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn blows_go_over_the_steps() {
        let mut animator = animator();
        animator.play(clip(0.25, 0.1, 1));
        animator.advance(0.0);
        let blow = |whole| Overlay {
            clip: clip(1.0, 0.0, 1),
            seconds: 0.5,
            whole,
        };
        animator.show_over(Some(blow(false)), true);
        let pose = animator.advance(0.0).unwrap();
        assert!((angle(&pose, 0) - 0.25).abs() < 1e-3);
        assert!((angle(&pose, SPINE) - 1.75).abs() < 1e-3);
        animator.show_over(Some(blow(true)), false);
        assert!((angle(&animator.advance(0.0).unwrap(), 0) - 1.0).abs() < 1e-3);
        // The steps come back slowly.
        animator.show_over(None, true);
        let pose = animator.advance(RELAX / 2.0).unwrap();
        assert!((0.5..0.75).contains(&angle(&pose, 0)));
        let pose = animator.advance(RELAX).unwrap();
        assert!((angle(&pose, 0) - 0.25).abs() < 1e-3);
    }

    #[test]
    fn steps_keep_their_rhythm() {
        let looped = |duration| {
            let mut clip = clip(0.0, 0.0, 1);
            (clip.cyclic, clip.duration) = (true, duration);
            clip
        };
        let mut animator = animator();
        animator.stride(looped(1.0));
        animator.advance(1.75);
        animator.stride(looped(2.0));
        assert_eq!(animator.action.as_ref().unwrap().seconds, 1.5);
        // A jump starts at its beginning.
        animator.stride(clip(0.0, 0.0, 1));
        assert_eq!(animator.action.as_ref().unwrap().seconds, 0.0);
    }

    #[test]
    fn only_actions_without_a_cycle_finish() {
        let mut animator = animator();
        animator.play(clip(0.0, 0.0, 1));
        animator.advance(0.5);
        assert_eq!(animator.finished(), None);
        animator.advance(1.0);
        assert_eq!(animator.finished(), Some(0.5));
    }
}
