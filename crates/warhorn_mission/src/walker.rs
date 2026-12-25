//! Characters and horses that walk through a scene.
//!
//! A walker is a capsule that hovers above the ground by the height of a step.
//! It slides along walls, and a ray below it finds the ground to stand on.
//! Steps and gentle slopes pass under the capsule, steep slopes stop it like a
//! wall, and ladders are surfaces that can be climbed however steep they are.
//!
//! The paces were measured from the animations (see docs/PLAN.md, section
//! 3.1). Everything else here is an estimate until it is compared with the
//! original game.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use avian3d::physics_transform::{PhysicsTransformConfig, PhysicsTransformSystems};
use avian3d::prelude::*;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::solid::{Known, Surface};

const TICKS_PER_SECOND: f64 = 60.0;
const GRAVITY: f32 = 9.8;
const TERMINAL_SPEED: f32 = 50.0;
/// The upward part of the normal of the steepest slope to stand on: 60 degrees.
/// The way up the walls of `town_9_walls` is a plain ramp of 59 degrees.
const WALKABLE: f32 = 0.5;
/// How far down the ground is followed without falling.
const FOLLOW: f32 = 0.4;
/// Falling ends this far above the ground: on a slope the capsule touches
/// before its middle does.
const LANDING: f32 = 0.15;
const CLIMBING_SPEED: f32 = 1.5;
/// Distance kept from every surface.
const SKIN: f32 = 0.01;
/// Radius of the foot that finds a ledge when the ray misses it.
const FOOT: f32 = 0.18;
/// Seconds without sinking after which a falling walker counts as standing,
/// and how long it then has to walk out of there.
const WEDGED: f32 = 0.3;
const FREEING: f32 = 1.5;
/// Radians per second at which a long body follows the slope.
const TILTING: f32 = 3.0;
/// Rises that need no smoothing.
const SMALL_STEP: f32 = 0.03;
/// How fast the shown height follows a step, per second.
const SMOOTHING: f32 = 12.0;

/// The size and strength of a walker.
#[derive(Debug, Clone, PartialEq)]
pub struct Build {
    pub radius: f32,
    pub height: f32,
    /// Half the length of the body, along the way it faces. Zero if upright.
    pub length: f32,
    /// The highest step it takes without jumping.
    pub step: f32,
    /// Meters per second squared.
    pub acceleration: f32,
    /// Radians per second.
    pub turning: f32,
    /// Meters per second at the start of a jump.
    pub jump: f32,
    pub climbs: bool,
}

impl Build {
    pub const HUMAN: Self = Self {
        radius: 0.3,
        height: 1.8,
        length: 0.0,
        step: 0.4,
        acceleration: 20.0,
        turning: 20.0,
        jump: 4.0,
        climbs: true,
    };
    pub const HORSE: Self = Self {
        radius: 0.4,
        height: 1.6,
        length: 0.8,
        step: 0.45,
        acceleration: 5.0,
        turning: 3.0,
        // The animation lifts it by another 0.45 m.
        jump: 4.0,
        climbs: false,
    };

    /// The body from `bottom` up, relative to the feet.
    fn collider(&self, bottom: f32) -> Collider {
        self.tilted(bottom, 0.0)
    }

    /// The same for a long body whose front is raised by an angle.
    fn tilted(&self, bottom: f32, pitch: f32) -> Collider {
        if self.length > 0.0 {
            let height = Vec3::Y * (self.height - self.radius).max(bottom + self.radius);
            let end = Quat::from_rotation_x(pitch) * Vec3::NEG_Z * self.length;
            return Collider::capsule_endpoints(self.radius, height - end, height + end);
        }
        Collider::capsule_endpoints(
            self.radius,
            Vec3::Y * (bottom + self.radius),
            Vec3::Y * (self.height - self.radius),
        )
    }
}

/// What a walker wants to do.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct Intent {
    /// Horizontal velocity.
    pub velocity: Vec3,
    /// Where to face; 0 looks along -z, and it grows to the left.
    pub yaw: f32,
    /// Stays set until the walker has jumped.
    pub jump: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Footing {
    Air,
    Ground,
    /// On a ladder that faces this way.
    Ladder(Vec3),
}

#[derive(Component, Debug, Clone)]
#[require(Intent, Transform)]
pub struct Walker {
    pub build: Build,
    /// Where the feet are.
    pub feet: Vec3,
    pub yaw: f32,
    pub velocity: Vec3,
    pub footing: Footing,
    /// Whether someone rides it.
    pub rider: bool,
    /// Whether it runs into the edge of the scene.
    pub at_exit: bool,
    /// Off while someone else moves it, such as the horse under a rider.
    pub active: bool,
    /// Nothing moves it: it is shown where it was last put.
    pub frozen: bool,
    /// Velocity by which others push it aside.
    pub push: Vec3,
    before: Vec3,
    yaw_before: f32,
    /// How far the shown height is behind the real one after a step.
    lag: f32,
    /// How steep the ground is along a long body, which lies on it. A level
    /// one would run its front into every hill.
    pitch: f32,
    /// The part of it that comes from the last tick. That tick is shown bit by
    /// bit, and so is this.
    step: f32,
    wedged: f32,
}

impl Walker {
    pub fn new(build: Build, feet: Vec3, yaw: f32) -> Self {
        Self {
            build,
            feet,
            yaw,
            velocity: Vec3::ZERO,
            footing: Footing::Air,
            rider: false,
            at_exit: false,
            active: true,
            frozen: false,
            push: Vec3::ZERO,
            before: feet,
            yaw_before: yaw,
            lag: 0.0,
            pitch: 0.0,
            step: 0.0,
            wedged: 0.0,
        }
    }

    /// Goes somewhere at once.
    pub fn teleport(&mut self, feet: Vec3, yaw: f32) {
        (self.feet, self.before) = (feet, feet);
        (self.yaw, self.yaw_before) = (yaw, yaw);
        self.velocity = Vec3::ZERO;
        (self.lag, self.step) = (0.0, 0.0);
        self.footing = Footing::Air;
    }

    pub fn grounded(&self) -> bool {
        self.footing != Footing::Air
    }

    /// Velocity as seen by the walker: to the right and forward.
    pub fn local_velocity(&self) -> Vec2 {
        let local = Quat::from_rotation_y(-self.yaw) * self.velocity;
        Vec2::new(local.x, -local.z)
    }
}

/// Where walkers may go, whatever is solid.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Limits {
    pub area: Rect,
    /// Walkers that fall below this height are put back to `start`.
    pub bottom: f32,
    pub start: Vec3,
}

/// Everything solid.
#[derive(SystemParam)]
pub struct Solid<'w, 's> {
    mover: MoveAndSlide<'w, 's>,
    surfaces: Query<'w, 's, &'static Surface>,
    known: Query<'w, 's, &'static Known>,
    parents: Query<'w, 's, &'static ChildOf>,
}

struct Support {
    height: f32,
    normal: Vec3,
    ladder: bool,
}

impl Solid<'_, '_> {
    fn is_exit(&self, entity: Entity) -> bool {
        self.surfaces.get(entity) == Ok(&Surface::Exit)
    }

    fn is_ladder(&self, entity: Entity) -> bool {
        self.surfaces.get(entity) == Ok(&Surface::Ladder)
    }

    /// How far a shape can go without touching anything.
    fn room(&self, shape: &Collider, feet: Vec3, turn: Quat, way: Vec3) -> f32 {
        let filter = SpatialQueryFilter::DEFAULT;
        (self.mover)
            .cast_move(shape, feet, turn, way, SKIN, &filter)
            .map_or(way.length(), |hit| hit.distance)
    }

    /// Finds a free place to stand next to `from`, the nearest first.
    pub fn place_near(&self, build: &Build, from: Vec3, yaw: f32) -> Option<Vec3> {
        let distances = [1.0, 1.4, 1.8, 2.4, 3.0, 4.0];
        // Left, right, then around.
        let angles = [0.0, 4.0, 2.0, 6.0, 1.0, 3.0, 5.0, 7.0].map(|a| a * PI / 4.0);
        (distances.into_iter())
            .flat_map(|d| angles.map(|a| Quat::from_rotation_y(yaw + a) * Vec3::NEG_X * d))
            .filter_map(|way| {
                let floor = self.support(from + way, 1.0, 1.0)?;
                let feet = (from + way).with_y(floor.height);
                (floor.normal.y >= WALKABLE).then_some(feet)
            })
            .find(|feet| self.has_room(build, from, *feet, yaw))
    }

    /// Finds the floor of a place next to `from`. In the open it may be much
    /// higher or lower, and the way there need not be straight.
    pub fn stand(&self, build: &Build, from: Vec3, at: Vec3, open: bool) -> Option<Vec3> {
        // The nearest floor first, so that nobody stands on a roof.
        let reaches: &[f32] = if open { &[1.0, 3.0, 12.0] } else { &[0.8] };
        reaches.iter().find_map(|reach| {
            let floor = self.support(at, *reach, *reach)?;
            let feet = at.with_y(floor.height);
            let level = (feet.y - from.y).abs() < 1.0;
            let direct = level && self.has_room(build, from, feet, 0.0);
            let free = open && self.fits(&build.collider(build.step), feet, Quat::IDENTITY);
            (floor.normal.y >= WALKABLE && (direct || free)).then_some(feet)
        })
    }

    /// Finds the floor of a place that is known to have one.
    pub fn floor(&self, build: &Build, at: Vec3) -> Option<Vec3> {
        let floor = self.support(at, 1.2, 1.2)?;
        let feet = at.with_y(floor.height);
        let fits = self.fits(&build.collider(build.step), feet, Quat::IDENTITY);
        (floor.normal.y >= WALKABLE && fits).then_some(feet)
    }

    /// Whether a walker has room here, and a straight way to it.
    fn has_room(&self, build: &Build, from: Vec3, feet: Vec3, yaw: f32) -> bool {
        let chest = Vec3::Y * build.height / 2.0;
        let turn = Quat::from_rotation_y(yaw);
        self.fits(&build.collider(build.step), feet, turn)
            && !self.blocked(from + chest, feet + chest)
    }

    /// Whether a shape touches nothing here.
    fn fits(&self, shape: &Collider, feet: Vec3, turn: Quat) -> bool {
        let filter = SpatialQueryFilter::DEFAULT;
        (self.mover.spatial_query)
            .shape_intersections(shape, feet, turn, &filter)
            .is_empty()
    }

    /// Finds what is below the feet, between `above` and `below` them.
    fn support(&self, feet: Vec3, above: f32, below: f32) -> Option<Support> {
        let filter = SpatialQueryFilter::DEFAULT;
        let query = &self.mover.spatial_query;
        let from = feet + Vec3::Y * above;
        if let Some(hit) = query.cast_ray(from, Dir3::NEG_Y, above + below, true, &filter) {
            // Triangles have no inside, so the normal may point down.
            let normal = hit.normal * hit.normal.y.signum();
            return Some(Support {
                height: from.y - hit.distance,
                normal,
                ladder: self.is_ladder(hit.entity),
            });
        }
        // Half of the foot is over the edge.
        let foot = Collider::sphere(FOOT);
        let config = ShapeCastConfig::from_max_distance(above + below);
        let start = from + Vec3::Y * FOOT;
        let hit = query.cast_shape(&foot, start, Quat::IDENTITY, Dir3::NEG_Y, &config, &filter)?;
        let ladder = self.is_ladder(hit.entity);
        // The contact with an edge leans; it is still a place to stand on.
        let edge = hit.normal1.y >= WALKABLE;
        (hit.distance > 0.0 && (edge || ladder)).then_some(Support {
            height: hit.point1.y,
            normal: if edge { Vec3::Y } else { hit.normal1 },
            ladder,
        })
    }

    /// The first thing between two points.
    pub fn between(&self, from: Vec3, to: Vec3, radius: f32) -> Option<f32> {
        let (direction, length) = Dir3::new_and_length(to - from).ok()?;
        let shape = Collider::sphere(radius);
        let config = ShapeCastConfig::from_max_distance(length);
        let filter = SpatialQueryFilter::DEFAULT;
        (self.mover.spatial_query)
            .cast_shape(&shape, from, Quat::IDENTITY, direction, &config, &filter)
            .map(|hit| hit.distance)
    }

    /// How far a straight line gets before it hits something.
    pub fn hit(&self, from: Vec3, to: Vec3) -> Option<f32> {
        let (direction, length) = Dir3::new_and_length(to - from).ok()?;
        let filter = SpatialQueryFilter::DEFAULT;
        (self.mover.spatial_query)
            .cast_ray(from, direction, length, true, &filter)
            .map(|hit| hit.distance)
    }

    /// The number of the scene prop that a straight line meets first, if that
    /// is what it meets.
    pub fn prop_hit(&self, from: Vec3, to: Vec3) -> Option<usize> {
        let (direction, length) = Dir3::new_and_length(to - from).ok()?;
        let filter = SpatialQueryFilter::DEFAULT;
        let query = &self.mover.spatial_query;
        let hit = query.cast_ray(from, direction, length, true, &filter)?;
        // The colliders of a body are children of what knows them.
        let owner = self
            .parents
            .get(hit.entity)
            .map_or(hit.entity, ChildOf::parent);
        self.known.get(owner).ok()?.prop
    }

    /// Whether a straight line crosses anything.
    pub fn blocked(&self, from: Vec3, to: Vec3) -> bool {
        self.hit(from, to).is_some()
    }
}

fn horizontal(v: Vec3) -> Vec3 {
    v.with_y(0.0)
}

/// The shorter way from one direction to another.
pub fn angle_between(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

fn toward(from: Vec3, to: Vec3, most: f32) -> Vec3 {
    from + (to - from).clamp_length_max(most)
}

impl Walker {
    fn tick(&mut self, intent: &mut Intent, solid: &Solid, seconds: f32) {
        self.before = self.feet;
        self.lag += std::mem::take(&mut self.step);
        let yaw_before = self.yaw;
        self.yaw_before = yaw_before;
        let most = self.build.turning * seconds;
        self.yaw += angle_between(self.yaw, intent.yaw).clamp(-most, most);
        let build = self.build.clone();
        if build.length > 0.0 && self.yaw != yaw_before {
            // A long body turns only where there is room for it.
            let body = build.tilted(build.step, self.pitch);
            let fits = |yaw| solid.fits(&body, self.feet, Quat::from_rotation_y(yaw));
            if !fits(self.yaw) && fits(yaw_before) {
                self.yaw = yaw_before;
            }
            // It goes where it faces.
            self.velocity = Quat::from_rotation_y(self.yaw - yaw_before) * self.velocity;
        }
        let turn = Quat::from_rotation_y(self.yaw);

        let mut velocity = match self.footing {
            Footing::Air => {
                // A little control in the air, as in most games.
                let v = toward(self.velocity.with_y(0.0), intent.velocity, 2.0 * seconds);
                v.with_y((self.velocity.y - GRAVITY * seconds).max(-TERMINAL_SPEED))
            }
            Footing::Ground => toward(
                horizontal(self.velocity),
                intent.velocity,
                build.acceleration * seconds,
            ),
            Footing::Ladder(normal) => {
                let mut wish = intent.velocity;
                // Those who go up or down do not slip off to the side.
                let front = horizontal(normal).normalize_or_zero();
                let straight = front * wish.dot(front);
                if (wish - straight).length() < straight.length() {
                    wish = straight;
                }
                let along = wish - normal * wish.dot(normal);
                along.normalize_or_zero() * intent.velocity.length().min(CLIMBING_SPEED)
            }
        };
        if std::mem::take(&mut intent.jump) && self.grounded() {
            velocity.y = build.jump;
            self.footing = Footing::Air;
        }
        let falling = self.footing == Footing::Air;
        let shape = build.tilted(if falling { 0.0 } else { build.step }, self.pitch);

        // Nobody is pushed off a ladder.
        let push = match self.footing {
            Footing::Ladder(_) => Vec3::ZERO,
            _ => horizontal(self.push),
        };
        let mut at_exit = false;
        let mut touched: Option<Vec3> = None;
        let config = MoveAndSlideConfig {
            skin_width: SKIN,
            ..default()
        };
        let moved = solid.mover.move_and_slide(
            &shape,
            self.feet,
            turn,
            velocity + push,
            Duration::from_secs_f32(seconds),
            &config,
            &SpatialQueryFilter::DEFAULT,
            |hit| {
                let normal = **hit.normal;
                at_exit |= solid.is_exit(hit.entity);
                if build.climbs && normal.y > 0.05 && solid.is_ladder(hit.entity) {
                    touched = Some(normal);
                } else if !falling
                    && (0.0..WALKABLE).contains(&normal.y)
                    && let Ok(wall) = Dir3::new(horizontal(normal))
                {
                    // Too steep to go up: treat it as a wall.
                    *hit.normal = wall;
                }
                MoveAndSlideHitResponse::Accept
            },
        );
        self.at_exit = at_exit;
        let mut feet = moved.position;
        // Being pushed out of a wall never pushes through the floor.
        feet.y = (feet.y).max(self.feet.y + (velocity.y * seconds).min(0.0) - 2.0 * SKIN);
        velocity = moved.projected_velocity - push;
        if self.rider {
            feet = self.keep_rider_clear(solid, feet, &mut velocity);
        }

        // Moving along a ladder does not touch it, but it is still there.
        let ladder = touched.or(match self.footing {
            Footing::Ladder(normal) if self.reaches(solid, feet, turn, normal) => Some(normal),
            _ => None,
        });
        let climbing = ladder.filter(|normal| intent.velocity.dot(*normal) < -0.1);
        let rising = falling && velocity.y > 0.0;
        let support = if rising {
            None
        } else {
            let below = match self.footing {
                _ if climbing.is_some() => 0.0,
                Footing::Air => LANDING,
                Footing::Ground => FOLLOW,
                Footing::Ladder(_) => 0.1,
            };
            solid.support(feet, build.step, below)
        };
        if let Some(slope) = &support
            && slope.normal.y < WALKABLE
            && !slope.ladder
            && slope.height > feet.y
        {
            // Too steep to stand on: slide down over it.
            let rise = Vec3::Y * (slope.height - feet.y);
            feet.y += solid.room(&shape, feet, turn, rise);
            velocity -= slope.normal * velocity.dot(slope.normal).min(0.0);
        }
        if build.length > 0.0 {
            let slope = support.as_ref().map_or(0.0, |s| {
                let rise = -s.normal.dot(turn * Vec3::NEG_Z);
                rise.atan2(s.normal.y.max(WALKABLE))
            });
            let most = TILTING * seconds;
            self.pitch += (slope - self.pitch).clamp(-most, most);
        }
        self.footing = match (support, climbing) {
            (Some(support), _) if support.normal.y >= WALKABLE => {
                self.stand(solid, &mut feet, &support, &shape, turn);
                velocity.y = 0.0;
                Footing::Ground
            }
            (_, Some(normal)) => Footing::Ladder(normal),
            (Some(support), None) if support.ladder && build.climbs => {
                // Stepping onto it from above; the feet are not lifted.
                if support.height < feet.y {
                    self.stand(solid, &mut feet, &support, &shape, turn);
                }
                Footing::Ladder(support.normal)
            }
            // Holding on without moving, or going down.
            _ => match (self.footing, ladder) {
                (Footing::Ladder(_), Some(normal)) => Footing::Ladder(normal),
                _ => Footing::Air,
            },
        };

        // Whatever went wrong, nobody ends up behind a wall.
        let chest = Vec3::Y * build.height / 2.0;
        if solid.blocked(self.feet + chest, feet + chest) {
            (feet, velocity) = (self.feet, Vec3::ZERO);
            self.yaw = yaw_before;
        }

        // Stuck between slopes that are all too steep.
        let sinks = self.feet.y - feet.y > 0.002;
        let hangs = self.footing == Footing::Air && velocity.y <= 0.0 && !sinks;
        self.wedged = if hangs || self.wedged < 0.0 {
            self.wedged + seconds
        } else {
            0.0
        };
        if self.wedged > WEDGED {
            self.wedged = -FREEING;
        }
        if hangs && self.wedged < 0.0 {
            self.footing = Footing::Ground;
            velocity.y = 0.0;
        }
        self.velocity = velocity;
        self.feet = feet;
    }

    /// Whether the ladder is still within reach.
    fn reaches(&self, solid: &Solid, feet: Vec3, turn: Quat, normal: Vec3) -> bool {
        let shape = self.build.collider(self.build.step);
        solid.room(&shape, feet, turn, -normal * 0.15) < 0.14
    }

    /// Puts the feet at a height, unless something is in the way. A step up
    /// under a low ceiling undoes the move.
    fn stand(
        &mut self,
        solid: &Solid,
        feet: &mut Vec3,
        support: &Support,
        shape: &Collider,
        turn: Quat,
    ) {
        let rise = support.height - feet.y;
        let room = solid.room(shape, *feet, turn, Vec3::Y * rise);
        if rise > 0.0 && room < rise - 2.0 * SKIN {
            *feet = self.feet;
            return;
        }
        let rise = rise.clamp(-room, room);
        feet.y += rise;
        // A slope is followed as it is; only steps are smoothed.
        let way = horizontal(*feet - self.feet);
        let slope = -way.dot(support.normal) / support.normal.y.max(0.1);
        if (rise - slope).abs() > SMALL_STEP {
            self.step = rise - slope;
        }
    }

    /// The horse is lower than its rider, whom a beam would knock off.
    fn keep_rider_clear(&self, solid: &Solid, feet: Vec3, velocity: &mut Vec3) -> Vec3 {
        let rider = Collider::capsule_endpoints(0.25, Vec3::Y * 1.75, Vec3::Y * 2.35);
        let way = feet - self.feet;
        let room = solid.room(&rider, self.feet, Quat::IDENTITY, way);
        if room >= way.length() - 1e-4 {
            return feet;
        }
        *velocity = Vec3::ZERO.with_y(velocity.y.min(0.0));
        self.feet + way.normalize_or_zero() * room
    }
}

fn walk(
    time: Res<Time>,
    solid: Solid,
    limits: Option<Res<Limits>>,
    mut walkers: Query<(&mut Walker, &mut Intent)>,
) {
    let limits = limits.as_deref();
    let _whole = warhorn_render::costs::span("walking");
    walkers.par_iter_mut().for_each(|(mut walker, mut intent)| {
        if !walker.active || walker.frozen {
            return;
        }
        walker.tick(&mut intent, &solid, time.delta_secs());
        if let Some(limits) = &limits {
            let place = limits.area.clamp_point(walker.feet.xz());
            walker.feet = Vec3::new(place.x, walker.feet.y, place.y);
            if walker.feet.y < limits.bottom || !walker.feet.is_finite() {
                let yaw = walker.yaw;
                walker.teleport(limits.start, yaw);
            }
        }
    });
}

/// Moves the walkers, sixty times per second.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Walking;

/// Shows walkers between their last two ticks, so that they move smoothly at
/// any frame rate.
fn show(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    mut walkers: Query<(&mut Walker, &mut Transform)>,
) {
    for (mut walker, mut transform) in &mut walkers {
        if !walker.active {
            continue;
        }
        walker.lag *= (-SMOOTHING * time.delta_secs()).exp();
        let progress = fixed.overstep_fraction();
        let between = walker.before.lerp(walker.feet, progress);
        let lag = walker.lag + walker.step * progress;
        transform.translation = between - Vec3::Y * lag;
        let turned = angle_between(walker.yaw_before, walker.yaw) * progress;
        transform.rotation = Quat::from_rotation_y(walker.yaw_before + turned);
    }
}

/// What is solid and has moved.
type MovedSolids = (Changed<Transform>, Or<(With<RigidBody>, With<Collider>)>);

/// The physics engine wants to know the places of all things before each tick.
/// That is a lot of work for the bones of a thousand fighters, who are not
/// solid at all, so it only happens when something solid has moved.
fn follow_solids(moved: Query<(), MovedSolids>, mut config: ResMut<PhysicsTransformConfig>) {
    config.propagate_before_physics = !moved.is_empty();
}

/// Runs after the walkers have been moved for this frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WalkersShown;

pub struct WalkerPlugin;

impl Plugin for WalkerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PhysicsPlugins::default())
            .insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND))
            .add_systems(FixedUpdate, walk.in_set(Walking))
            .add_systems(
                FixedPostUpdate,
                follow_solids
                    .in_set(PhysicsSystems::Prepare)
                    .before(PhysicsTransformSystems::Propagate),
            )
            .add_systems(Update, show.in_set(WalkersShown));
    }
}
