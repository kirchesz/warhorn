//! Poses of a skeleton: sampling, mixing and playing animations. Everything
//! here is in Warband axes and works without a window. The conventions were
//! measured; see docs/PLAN.md, section 3.1.

use std::sync::Arc;

use bevy::math::{Mat3, Mat4, Quat, Vec3};
use warhorn_formats::brf::{Animation, Skeleton};
use warhorn_formats::text::Sequence;

/// Sequence flag: starts over when it reaches the end.
const CYCLIC: i64 = 0x1000_0000;
/// The part of the sequence flags that slows down the transition into it.
const BLEND_MASK: i64 = 0xff;
/// Seconds per blend step. A guess: it makes most transitions 0.1 to 0.2 s.
const BLEND_STEP: f32 = 1.0 / 30.0;
/// Seconds for sequences that name no blend.
const DEFAULT_BLEND: f32 = 0.15;
/// Riding animations lift the pelvis onto the horse by more than this.
const RIDING_LIFT: f32 = 0.5;

/// Where the bones of a skeleton are when it is not animated: relative to the
/// parent bone for `local`, relative to the model for `model`.
pub struct RestPose {
    pub local: Vec<(Quat, Vec3)>,
    pub parents: Vec<Option<usize>>,
    pub model: Vec<Mat4>,
}

impl RestPose {
    pub fn new(skeleton: &Skeleton) -> Self {
        let mut out = Self {
            local: Vec::new(),
            parents: Vec::new(),
            model: Vec::new(),
        };
        for (index, bone) in skeleton.bones.iter().enumerate() {
            // The rows of the matrix are the axes of the bone.
            let [x, y, z] = bone.rotation.map(Vec3::from_array);
            let rotation = Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize();
            let translation = Vec3::from_array(bone.translation);
            let parent = usize::try_from(bone.parent).ok().filter(|p| *p < index);
            let local = Mat4::from_rotation_translation(rotation, translation);
            out.model
                .push(parent.map_or(local, |p| out.model[p] * local));
            out.local.push((rotation, translation));
            out.parents.push(parent);
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    /// Moves the root bone away from its place in the rest pose.
    pub offset: Vec3,
    /// The rotation of every bone relative to its parent.
    pub rotations: Vec<Quat>,
}

/// The keys around a frame and how far it is between them.
fn around<K>(keys: &[K], frame: f32, time: impl Fn(&K) -> i32) -> Option<(&K, &K, f32)> {
    let after = keys.partition_point(|k| time(k) as f32 <= frame);
    let from = keys.get(after.saturating_sub(1))?;
    let to = keys.get(after).unwrap_or(from);
    let length = (time(to) - time(from)) as f32;
    let amount = if length > 0.0 {
        ((frame - time(from) as f32) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some((from, to, amount))
}

/// The shortest way between two rotations.
fn turn(from: Quat, to: Quat, amount: f32) -> Quat {
    // Quat::lerp picks the nearer of the two signs and normalizes.
    from.lerp(to, amount)
}

/// The file stores x, y, z, w, not always at unit length.
fn rotation(quaternion: [f32; 4]) -> Quat {
    let q = Quat::from_array(quaternion);
    if q.length_squared() > 1e-6 && q.is_finite() {
        q.normalize()
    } else {
        Quat::IDENTITY
    }
}

impl Pose {
    /// Frames before the first key and after the last one hold still.
    pub fn sample(animation: &Animation, frame: f32) -> Self {
        let rotations = (animation.bones.iter())
            .map(|keys| {
                around(keys, frame, |k| k.frame).map_or(Quat::IDENTITY, |(from, to, amount)| {
                    turn(rotation(from.quaternion), rotation(to.quaternion), amount)
                })
            })
            .collect();
        let offset = around(&animation.translations, frame, |k| k.frame).map_or(
            Vec3::ZERO,
            |(from, to, amount)| {
                Vec3::from_array(from.offset).lerp(Vec3::from_array(to.offset), amount)
            },
        );
        Self { offset, rotations }
    }

    /// Goes from this pose (0) to another one (1).
    pub fn mix(&self, to: &Self, amount: f32) -> Self {
        Self {
            offset: self.offset.lerp(to.offset, amount),
            rotations: (self.rotations.iter().zip(&to.rotations))
                .map(|(a, b)| turn(*a, *b, amount))
                .collect(),
        }
    }

    /// Takes the bones from `first` on, whose parent is the root, from another
    /// pose. They face where they faced there, however the root is turned:
    /// thrusts turn the hips, and point forward only like this.
    pub fn with_upper_body(mut self, other: &Self, first: usize) -> Self {
        for (mine, theirs) in (self.rotations.iter_mut().zip(&other.rotations)).skip(first) {
            *mine = *theirs;
        }
        if let ([root, ..], [theirs, ..]) = (&self.rotations[..], &other.rotations[..])
            && first < self.rotations.len()
        {
            let turn = root.inverse() * *theirs;
            self.rotations[first] = turn * self.rotations[first];
        }
        self
    }

    /// Turns the bones from `first` on, whose parent is the root, as seen from
    /// the model.
    pub fn turn_upper_body(&mut self, first: usize, turn: Quat) {
        if let Some(root) = self.rotations.first().copied()
            && let Some(bone) = self.rotations.get_mut(first)
        {
            *bone = root.inverse() * turn * root * *bone;
        }
    }

    /// Turns a bone and what hangs on it, as seen from the model.
    pub fn turn_bone(&mut self, rest: &RestPose, first: usize, turn: Quat) {
        let mut above = Quat::IDENTITY;
        let mut next = rest.parents.get(first).copied().flatten();
        while let Some(index) = next {
            above = self.rotations.get(index).copied().unwrap_or(Quat::IDENTITY) * above;
            next = rest.parents[index];
        }
        if let Some(bone) = self.rotations.get_mut(first) {
            *bone = above.inverse() * turn * above * *bone;
        }
    }

    /// Where the bones are relative to the model.
    pub fn model(&self, rest: &RestPose) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(rest.local.len());
        for (index, parent) in rest.parents.iter().enumerate() {
            let place = rest.local[index].1 + if index == 0 { self.offset } else { Vec3::ZERO };
            let local = Mat4::from_rotation_translation(self.rotations[index], place);
            out.push(parent.map_or(local, |p| out[p] * local));
        }
        out
    }
}

/// A piece of an animation, played at the speed the action asks for.
#[derive(Clone)]
pub struct Clip {
    animation: Arc<Animation>,
    begin: f32,
    end: f32,
    pub duration: f32,
    pub cyclic: bool,
    /// Seconds to get into it from the pose before.
    pub blend: f32,
}

impl Clip {
    pub fn new(sequence: &Sequence, animation: Arc<Animation>) -> Self {
        let steps = sequence.flags & BLEND_MASK;
        Self {
            animation,
            begin: sequence.begin as f32,
            end: sequence.end as f32,
            duration: sequence.duration.max(0.01),
            cyclic: sequence.flags & CYCLIC != 0,
            blend: if steps == 0 {
                DEFAULT_BLEND
            } else {
                (steps - 1) as f32 * BLEND_STEP
            },
        }
    }

    pub fn bones(&self) -> usize {
        self.animation.bones.len()
    }

    /// Some sequences begin at a later frame than they end. They play
    /// backwards.
    pub fn frame(&self, seconds: f32) -> f32 {
        let progress = seconds / self.duration;
        let progress = if self.cyclic {
            progress.rem_euclid(1.0)
        } else {
            progress.clamp(0.0, 1.0)
        };
        self.begin + (self.end - self.begin) * progress
    }

    pub fn pose(&self, seconds: f32) -> Pose {
        Pose::sample(&self.animation, self.frame(seconds))
    }

    pub fn is_riding(&self) -> bool {
        self.pose(0.0).offset.z > RIDING_LIFT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;
    use warhorn_formats::brf::{Bone, RotationKey, TranslationKey};

    fn skeleton() -> Skeleton {
        // The second bone is turned a quarter to the left and stands on top
        // of the first one.
        let turned = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let straight = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let bones = [(-1, straight), (0, turned), (1, straight)];
        Skeleton {
            name: "test".into(),
            bones: (bones.into_iter())
                .map(|(parent, rotation)| Bone {
                    parent,
                    name: String::new(),
                    unknown: 0,
                    rotation,
                    translation: [1.0, 0.0, 0.0],
                })
                .collect(),
        }
    }

    fn quarter_turn() -> Animation {
        let key = |frame, angle: f32| RotationKey {
            frame,
            // Not at unit length, as in some game files.
            quaternion: (Quat::from_rotation_z(angle) * 0.9).to_array(),
        };
        Animation {
            name: "test".into(),
            bones: vec![vec![key(10, 0.0), key(20, FRAC_PI_2)]; 3],
            translations: vec![
                TranslationKey {
                    frame: 10,
                    offset: [0.0; 3],
                },
                TranslationKey {
                    frame: 20,
                    offset: [0.0, 0.0, 2.0],
                },
            ],
        }
    }

    fn sequence(begin: i64, end: i64, flags: i64) -> Sequence {
        Sequence {
            duration: 2.0,
            animation: "test".into(),
            begin,
            end,
            flags,
            flags2: 0,
            displacement: [0.0; 3],
            ragdoll: 0.0,
        }
    }

    #[test]
    fn rest_pose_uses_matrix_rows_as_axes() {
        let rest = RestPose::new(&skeleton());
        // The third bone lies along the turned x axis of the second one.
        let place = rest.model[2].transform_point3(Vec3::ZERO);
        assert!(place.distance(Vec3::new(2.0, 1.0, 0.0)) < 1e-5, "{place}");
    }

    #[test]
    fn sampling_interpolates_and_holds_the_ends() {
        let animation = quarter_turn();
        for (frame, angle, height) in [
            (0.0, 0.0, 0.0),
            (15.0, FRAC_PI_2 / 2.0, 1.0),
            (20.0, FRAC_PI_2, 2.0),
            (99.0, FRAC_PI_2, 2.0),
        ] {
            let pose = Pose::sample(&animation, frame);
            let expected = Quat::from_rotation_z(angle);
            assert!(pose.rotations[1].angle_between(expected) < 1e-3, "{frame}");
            assert!((pose.offset.z - height).abs() < 1e-5, "{frame}");
        }
    }

    #[test]
    fn opposite_signs_are_the_same_rotation() {
        let q = Quat::from_rotation_z(0.4);
        assert!(turn(q, -q, 0.5).angle_between(q) < 1e-3);
    }

    #[test]
    fn reversed_sequences_play_backwards() {
        let clip = Clip::new(&sequence(20, 10, 0), Arc::new(quarter_turn()));
        assert_eq!(clip.frame(0.0), 20.0);
        assert_eq!(clip.frame(0.5), 17.5);
        // It stops at the end.
        assert_eq!(clip.frame(9.0), 10.0);
    }

    #[test]
    fn cyclic_sequences_start_over() {
        let clip = Clip::new(&sequence(10, 20, CYCLIC), Arc::new(quarter_turn()));
        assert_eq!(clip.frame(5.0), 15.0);
    }

    #[test]
    fn upper_body_can_come_from_another_pose() {
        let animation = quarter_turn();
        let (legs, arms) = (
            Pose::sample(&animation, 10.0),
            Pose::sample(&animation, 20.0),
        );
        let both = legs.clone().with_upper_body(&arms, 1);
        assert_eq!(both.rotations[0], legs.rotations[0]);
        assert_eq!(both.rotations[2..], arms.rotations[2..]);
        assert_eq!(both.offset, legs.offset);
        // It faces the same way, although the root does not.
        let facing = |p: &Pose| p.rotations[0] * p.rotations[1];
        assert!(facing(&both).angle_between(facing(&arms)) < 1e-3);
        let mut turned = both.clone();
        turned.turn_upper_body(1, Quat::from_rotation_z(0.5));
        let expected = Quat::from_rotation_z(0.5) * facing(&both);
        assert!(facing(&turned).angle_between(expected) < 1e-3);
    }

    #[test]
    fn animated_bones_keep_their_length() {
        let rest = RestPose::new(&skeleton());
        let model = Pose::sample(&quarter_turn(), 20.0).model(&rest);
        let at = |i: usize| model[i].transform_point3(Vec3::ZERO);
        assert!((at(1).distance(at(0)) - 1.0).abs() < 1e-5);
        assert_eq!(at(0), Vec3::new(1.0, 0.0, 2.0));
    }
}
