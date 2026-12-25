//! The motions of a fight: how long they take, and where the weapon goes.
//!
//! Actions of the module give the times. Their animations give the path of
//! the weapon, sampled once for everyone, so that a fight needs no skeletons.

use std::collections::HashMap;

use bevy::math::{Mat4, Quat, Vec3};
use warhorn_data::{Module, Resources};
use warhorn_render::pose::{Clip, Pose, RestPose};
use warhorn_render::to_bevy_vec;

/// The first bone above the waist; the legs do something else.
const SPINE: usize = 7;
const HAND: &str = "item.R";
/// Moments for which the path of a weapon is kept.
const SAMPLES: usize = 16;
/// Seconds to raise a loaded crossbow until it can shoot. The action takes
/// longer.
const RAISE_CROSSBOW: f32 = 0.3;
/// A blade is dangerous while it is at least this fast, compared with its
/// highest speed.
const DANGEROUS: f32 = 0.35;

/// Where a blow comes from, as the attacker sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    Thrust,
    Over,
    Right,
    Left,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Thrust, Self::Over, Self::Right, Self::Left];

    /// The number that scripts use for it.
    pub fn number(self) -> i64 {
        match self {
            Self::Thrust => 0,
            Self::Right => 1,
            Self::Left => 2,
            Self::Over => 3,
        }
    }

    pub fn from_number(number: i64) -> Option<Self> {
        (Self::ALL.into_iter()).find(|way| way.number() == number)
    }

    /// Whether it is a swing from one side to the other.
    pub fn is_sideways(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    /// Where the victim has to hold a weapon to stop it.
    pub fn answer(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
            same => same,
        }
    }
}

/// How a weapon is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    Fist,
    One,
    Two,
    Staff,
    /// A long shaft in one hand.
    Lance,
    Bow,
    Crossbow,
    Javelin,
    Knife,
    Axe,
    Stone,
}

/// The middle part of the names of its actions.
fn blow(style: Style, way: Way, mounted: bool) -> &'static str {
    match (style, way) {
        (Style::Fist, Way::Thrust) => "direct_fist",
        (Style::Fist, Way::Over) => "uppercut_fist",
        (Style::Fist, Way::Right) => "swingright_fist",
        (Style::Fist, Way::Left) => "swingleft_fist",
        (Style::Lance, _) => "thrust_onehanded_lance",
        (Style::Staff, Way::Right) if mounted => "slash_horseback_polearm_right",
        (Style::Staff, Way::Left) if mounted => "slash_horseback_polearm_left",
        (_, Way::Thrust) if mounted => "thrust_onehanded_horseback",
        (_, Way::Over) if mounted => "overswing_onehanded",
        (_, Way::Right) if mounted => "slash_horseback_right",
        (_, Way::Left) if mounted => "slash_horseback_left",
        (Style::Two, Way::Thrust) => "thrust_twohanded",
        (Style::Two, Way::Over) => "overswing_twohanded",
        (Style::Two, Way::Right) => "slashright_twohanded",
        (Style::Two, Way::Left) => "slashleft_twohanded",
        (Style::Staff, Way::Thrust) => "thrust_staff",
        (Style::Staff, Way::Over) => "overswing_staff",
        (Style::Staff, Way::Right) => "slashright_staff",
        (Style::Staff, Way::Left) => "slashleft_staff",
        (Style::Bow, _) if mounted => "bow_mounted",
        (Style::Bow, _) => "bow",
        (Style::Crossbow, _) => "crossbow",
        (Style::Javelin, _) => "javelin",
        (Style::Knife, _) => "throwing_knife",
        (Style::Axe, _) => "throwing_axe",
        (Style::Stone, _) => "stone",
        (Style::One, Way::Thrust) => "thrust_onehanded",
        (Style::One, Way::Over) => "overswing_onehanded",
        (Style::One, Way::Right) => "slashright_onehanded",
        (Style::One, Way::Left) => "slashleft_onehanded",
    }
}

/// The name of the action that holds a weapon in the way of a blow.
pub fn guard(style: Style, way: Way) -> String {
    let hands = match style {
        Style::Fist => return "defend_fist".into(),
        Style::Two if way == Way::Thrust => "greatsword",
        Style::Two => "twohanded",
        Style::Staff => "staff",
        _ => "onehanded",
    };
    let side = match way {
        Way::Thrust => "forward",
        Way::Over => "up",
        Way::Right => "right",
        Way::Left => "left",
    };
    format!("defend_{side}_{hands}")
}

/// The hand and the direction of the weapon, relative to the feet of someone
/// who looks along -z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub hand: Vec3,
    pub along: Vec3,
}

/// One kind of blow, throw or shot.
#[derive(Debug, Clone, PartialEq)]
pub struct Motion {
    pub name: &'static str,
    /// Seconds.
    pub ready: f32,
    pub release: f32,
    /// After hitting a shield, and after hitting a weapon.
    pub blocked: f32,
    pub parried: f32,
    /// The weapon at even steps of the release.
    pub path: Vec<Hold>,
    /// The part of the release in which it hurts.
    pub danger: [f32; 2],
}

impl Motion {
    /// The weapon at a moment of the release, from 0 to 1.
    pub fn hold(&self, progress: f32) -> Hold {
        let at = progress.clamp(0.0, 1.0) * (self.path.len() - 1) as f32;
        let (from, to) = (at.floor() as usize, at.ceil() as usize);
        let (a, b) = (self.path[from], self.path[to]);
        Hold {
            hand: a.hand.lerp(b.hand, at.fract()),
            along: a.along.lerp(b.along, at.fract()).normalize_or(Vec3::NEG_Z),
        }
    }

    /// A weapon that goes from one side to the other, or forward. It stands
    /// in for motions that a module does not have.
    pub fn simple(name: &'static str, way: Way, mounted: bool) -> Self {
        let lift = Vec3::Y * if mounted { 0.65 } else { 0.0 };
        let path: Vec<Hold> = (0..SAMPLES)
            .map(|i| {
                let t = i as f32 / (SAMPLES - 1) as f32;
                let (hand, turn) = match way {
                    Way::Thrust => (Vec3::new(0.1, 1.3, 0.3 - t), Quat::IDENTITY),
                    Way::Over => (
                        Vec3::new(0.1, 1.7 - 0.5 * t, -0.4),
                        Quat::from_rotation_x(1.8 - 2.4 * t),
                    ),
                    Way::Right => (
                        Vec3::new(0.3 - 0.4 * t, 1.3, -0.4),
                        Quat::from_rotation_y(-1.8 + 3.0 * t),
                    ),
                    Way::Left => (
                        Vec3::new(-0.1 + 0.4 * t, 1.3, -0.4),
                        Quat::from_rotation_y(1.8 - 3.0 * t),
                    ),
                };
                Hold {
                    hand: hand + lift,
                    along: turn * Vec3::NEG_Z,
                }
            })
            .collect();
        Self {
            name,
            ready: 0.35,
            release: 0.6,
            blocked: 0.3,
            parried: 0.6,
            danger: danger(&path),
            path,
        }
    }
}

/// Finds the moments in which the end of a weapon moves fast.
fn danger(path: &[Hold]) -> [f32; 2] {
    let tip = |hold: &Hold| hold.hand + hold.along;
    let speeds: Vec<f32> = (path.windows(2))
        .map(|w| tip(&w[0]).distance(tip(&w[1])))
        .collect();
    let least = speeds.iter().copied().fold(0.0, f32::max) * DANGEROUS;
    let first = speeds.iter().position(|s| *s >= least).unwrap_or(0);
    let last = speeds.iter().rposition(|s| *s >= least).unwrap_or(0) + 1;
    [first, last].map(|i| i as f32 / speeds.len().max(1) as f32)
}

/// All motions of a module.
#[derive(Debug, Clone, Default)]
pub struct Moves {
    blows: HashMap<(&'static str, bool), Motion>,
    seconds: HashMap<String, f32>,
}

const STYLES: [Style; 11] = [
    Style::Fist,
    Style::One,
    Style::Two,
    Style::Staff,
    Style::Lance,
    Style::Bow,
    Style::Crossbow,
    Style::Javelin,
    Style::Knife,
    Style::Axe,
    Style::Stone,
];

impl Moves {
    /// Motions that need no files.
    pub fn simple() -> Self {
        let mut out = Self::default();
        out.fill(Motion::simple);
        out
    }

    /// Lets a strike take so many seconds.
    #[cfg(test)]
    pub(super) fn last(&mut self, style: Style, way: Way, mounted: bool, seconds: f32) {
        let motion = self.blows.get_mut(&(blow(style, way, mounted), mounted));
        motion.unwrap().release = seconds;
    }

    #[cfg(test)]
    pub(super) fn raised_crossbow() -> f32 {
        RAISE_CROSSBOW
    }

    fn fill(&mut self, make: impl Fn(&'static str, Way, bool) -> Motion) {
        for style in STYLES {
            for way in Way::ALL {
                for mounted in [false, true] {
                    let name = blow(style, way, mounted);
                    (self.blows)
                        .entry((name, mounted))
                        .or_insert_with(|| make(name, way, mounted));
                }
            }
        }
    }

    pub fn new(module: &Module, data: &Resources) -> Self {
        let mut out = Self {
            seconds: (module.actions.iter())
                .filter_map(|a| Some((a.name.clone(), a.sequences.first()?.duration)))
                .collect(),
            ..Self::default()
        };
        let clip = |name: &str| {
            let action = module.actions.iter().find(|a| a.name == name)?;
            let sequence = action.sequences.first()?;
            Some(Clip::new(sequence, data.animation(&sequence.animation)?))
        };
        let skeleton = data.skeleton("skel_human");
        let body = skeleton.and_then(|skeleton| {
            let hand = skeleton.bones.iter().position(|b| b.name == HAND)?;
            Some((RestPose::new(skeleton), hand))
        });
        // The legs of someone who stands, and of a rider.
        let below = ["stand_man", "ride_0"].map(|name| clip(name).map(|c| c.pose(0.0)));
        let seconds = out.seconds.clone();
        let time = |name: String, other: f32| seconds.get(&name).copied().unwrap_or(other);
        let path = |name: &str, mounted: bool| {
            let ((rest, hand), clip) = (body.as_ref()?, clip(name)?);
            let below = below[usize::from(mounted)].as_ref()?;
            if clip.bones() != rest.local.len() || below.rotations.len() != clip.bones() {
                return None;
            }
            let hold = |i: usize| {
                let seconds = clip.duration * i as f32 / (SAMPLES - 1) as f32;
                let pose: Pose = below.clone().with_upper_body(&clip.pose(seconds), SPINE);
                hold(&pose.model(rest)[*hand])
            };
            Some((0..SAMPLES).map(hold).collect::<Vec<_>>())
        };
        out.fill(|name, way, mounted| {
            let mut motion = Motion::simple(name, way, mounted);
            motion.ready = time(format!("ready_{name}"), motion.ready);
            if name == "crossbow" {
                motion.ready = RAISE_CROSSBOW;
            }
            motion.release = time(format!("release_{name}"), motion.release);
            motion.blocked = time(format!("blocked_{name}"), motion.blocked);
            motion.parried = time(format!("parried_{name}"), motion.parried);
            // A fist has no blade that would show where it goes.
            let bare = name.ends_with("_fist");
            let path = path(&format!("release_{name}"), mounted).filter(|_| !bare);
            if let Some(path) = path {
                motion.danger = danger(&path);
                motion.path = path;
            }
            motion
        });
        out
    }

    pub fn blow(&self, style: Style, way: Way, mounted: bool) -> &Motion {
        &self.blows[&(blow(style, way, mounted), mounted)]
    }

    /// Seconds to load a crossbow, with the action that is shown.
    pub fn reload(&self, mounted: bool) -> f32 {
        let (action, usual) = if mounted {
            ("reload_crossbow_horseback", 1.6)
        } else {
            ("reload_crossbow", 1.0)
        };
        self.seconds(action, usual)
    }

    pub fn seconds(&self, action: &str, other: f32) -> f32 {
        self.seconds.get(action).copied().unwrap_or(other)
    }
}

fn hold(bone: &Mat4) -> Hold {
    let vector = |v: Vec3| to_bevy_vec(v.to_array());
    Hold {
        hand: vector(bone.w_axis.truncate()),
        // Weapons are modeled along the y axis of the hand.
        along: vector(bone.y_axis.truncate()).normalize_or(Vec3::NEG_Z),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_vfs::GameDir;

    #[test]
    fn blades_are_dangerous_in_the_middle_of_a_swing() {
        let moves = Moves::simple();
        for way in Way::ALL {
            let motion = moves.blow(Style::One, way, false);
            let [from, to] = motion.danger;
            assert!(from < 0.3 && to > 0.7, "{way:?} {from} {to}");
        }
        let swing = moves.blow(Style::One, Way::Right, false);
        assert!(swing.hold(0.0).along.x > 0.5);
        assert!(swing.hold(1.0).along.x < -0.5);
    }

    /// The names say which side a blow comes from.
    #[test]
    #[ignore = "needs the game"]
    fn weapons_move_the_way_they_are_called() {
        let game = GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&game, "Native").unwrap();
        let data = Resources::load(&game, "Native").unwrap();
        let moves = Moves::new(&module, &data);
        for style in [Style::One, Style::Two, Style::Staff, Style::Lance] {
            for (mounted, way) in [false, true]
                .into_iter()
                .flat_map(|m| Way::ALL.map(|way| (m, way)))
            {
                let motion = moves.blow(style, way, mounted);
                let tip = |t: f32| {
                    let hold = motion.hold(t);
                    hold.hand + hold.along
                };
                let [from, to] = motion.danger;
                let way = if style == Style::Lance {
                    Way::Thrust
                } else {
                    way
                };
                let gone = tip(to) - tip(from);
                let right = match way {
                    Way::Right => gone.x < -0.9,
                    Way::Left => gone.x > 0.9,
                    Way::Over => gone.y < -0.7 && gone.z < -0.7,
                    Way::Thrust => gone.z < -0.6 && gone.x.abs() < 0.3,
                };
                assert!(right, "{} {mounted}: {gone}", motion.name);
            }
        }
    }
}
