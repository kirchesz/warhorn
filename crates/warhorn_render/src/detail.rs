//! Shows simpler meshes of what is farther away. The game brings them along,
//! with names that end in `.lod1` and so on. Up to what distance which one is
//! shown was measured in version 1.174: `docs/specs/scenes-and-missions.md`,
//! section 7.

use bevy::prelude::*;

/// The full mesh is shown up to 10 m, times the root of
/// `(width + height) / 2300 × (0.75 + 0.5 × detail) × 75° / view`: the window
/// in pixels, the option for the detail of characters and the view from top to
/// bottom.
const NEAREST: f32 = 10.0;
const PIXELS: f32 = 2300.0;
const DETAIL_BASE: f32 = 0.75;
const DETAIL_GAIN: f32 = 0.5;
const VIEW: f32 = 75.0 * std::f32::consts::PI / 180.0;
/// So many times as far begin the levels from 1 to 4.
const FROM: [f32; 4] = [1.0, 2.0, 4.0, 8.0];
/// Nobody who walks along such a distance flickers: a better mesh comes back
/// only a little nearer than where it was left. An estimate of our own.
const SLACK: f32 = 0.05;

/// The distance in meters up to which the full mesh is shown. The window is in
/// pixels, the view in radians, the detail from 0 to 1.
pub fn distance(window: Vec2, view: f32, detail: f32) -> f32 {
    let detail = DETAIL_BASE + DETAIL_GAIN * detail.clamp(0.0, 1.0);
    NEAREST * ((window.x + window.y) / PIXELS * detail * VIEW / view.max(0.01)).sqrt()
}
/// The meshes of one part of a model, the best first.
#[derive(Component, Debug, Clone)]
pub struct Levels {
    meshes: Vec<Handle<Mesh>>,
    shown: usize,
}

impl Levels {
    /// `None` if there is nothing to choose from.
    pub fn new(meshes: Vec<Handle<Mesh>>) -> Option<Self> {
        (meshes.len() > 1).then_some(Self { meshes, shown: 0 })
    }

    /// Takes other meshes of the same part and returns the one to show now.
    pub fn change(&mut self, meshes: Vec<Handle<Mesh>>) -> Option<Handle<Mesh>> {
        if meshes.is_empty() {
            return None;
        }
        self.meshes = meshes;
        self.shown = self.shown.min(self.meshes.len() - 1);
        Some(self.meshes[self.shown].clone())
    }

    /// Which one is shown, and how many there are.
    pub fn state(&self) -> (usize, usize) {
        (self.shown, self.meshes.len())
    }
}

/// Everything that hangs on an entity with this shows its full meshes: whoever
/// stands in a window. Those have cameras of their own, far from that of the
/// scene, and the original shows full meshes there, however small the picture
/// is (`docs/specs/interface-and-effects.md`, section 5).
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct AlwaysFull;

/// How much detail there is.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Detail {
    /// The best meshes are shown so many times farther away than the rule of
    /// the original says.
    pub times: f32,
    /// The option of the player for the detail of characters, from 0 to 1.
    pub character: f32,
}

impl Default for Detail {
    fn default() -> Self {
        Self {
            times: 1.0,
            character: 0.5,
        }
    }
}

/// The level for a distance, counted in distances of the full mesh, if another
/// one is shown now.
fn level(distance: f32, shown: usize) -> usize {
    let mut level = 0;
    for (index, from) in FROM.into_iter().enumerate() {
        let slack = if index < shown { 1.0 - SLACK } else { 1.0 };
        if distance > from * slack {
            level = index + 1;
        }
    }
    level
}

/// Whether this camera shows the scene: those that paint faces and figures are
/// drawn in another order.
pub fn shows_the_scene(camera: &Camera) -> bool {
    camera.is_active && camera.order == 0
}

fn choose(
    detail: Res<Detail>,
    cameras: Query<(&Camera, &GlobalTransform, &Projection), With<Camera3d>>,
    mut parts: Query<(Entity, &GlobalTransform, &mut Levels, &mut Mesh3d)>,
    full_ones: Query<(), With<AlwaysFull>>,
    parents: Query<&ChildOf>,
) {
    let camera = cameras.iter().find(|(camera, ..)| shows_the_scene(camera));
    let Some((active, camera, projection)) = camera else {
        return;
    };
    let full = full_distance(active, projection, &detail);
    let Some(full) = full else {
        return;
    };
    let eye = camera.translation();
    parts
        .par_iter_mut()
        .for_each(|(part, place, mut levels, mut mesh)| {
            let distance = place.translation().distance(eye) / full;
            let mut level = level(distance, levels.shown).min(levels.meshes.len() - 1);
            // Looked up only when something would change, so that the soldiers
            // of a battle do not pay for it in every frame.
            let stays_full = |part| {
                full_ones.contains(part)
                    || (parents.iter_ancestors(part)).any(|above| full_ones.contains(above))
            };
            if level != levels.shown && stays_full(part) {
                level = 0;
            }
            if level != levels.shown {
                mesh.0 = levels.meshes[level].clone();
                levels.shown = level;
            }
        });
}

/// The distance up to which this camera shows full meshes, with a window.
pub fn full_distance(camera: &Camera, projection: &Projection, detail: &Detail) -> Option<f32> {
    let window = camera.physical_viewport_size()?.as_vec2();
    let view = match projection {
        Projection::Perspective(view) => view.fov,
        _ => VIEW,
    };
    Some(distance(window, view, detail.character) * detail.times.max(0.01))
}

pub struct DetailPlugin;

impl Plugin for DetailPlugin {
    fn build(&self, app: &mut App) {
        // Places are those of the last frame, which is near enough.
        app.init_resource::<Detail>().add_systems(Update, choose);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::Viewport;
    use bevy::camera::visibility::RenderLayers;

    #[test]
    fn the_camera_of_the_scene_chooses() {
        let camera = |order, away: f32| {
            let window = Viewport {
                physical_size: UVec2::new(1920, 1080),
                ..default()
            };
            (
                Camera3d::default(),
                Camera {
                    order,
                    viewport: Some(window),
                    ..default()
                },
                GlobalTransform::from_xyz(0.0, 0.0, away),
            )
        };
        // The console lets the camera of the scene see a layer of its own. Both
        // ways round, so that the order of the two in a query decides nothing.
        for layered in [0, 1] {
            let mut app = App::new();
            app.add_plugins((TaskPoolPlugin::default(), DetailPlugin));
            // One that paints a face stands where the thing is.
            for (order, away) in [(1, 500.0), (0, 0.0)] {
                let mut spawned = app.world_mut().spawn(camera(order, away));
                if order == layered {
                    spawned.insert(RenderLayers::from_layers(&[0, 1]));
                }
            }
            let levels = Levels::new(vec![default(); 3]).unwrap();
            let far = GlobalTransform::from_xyz(0.0, 0.0, 500.0);
            let part = app.world_mut().spawn((far, levels, Mesh3d::default())).id();
            app.update();
            let shown = app.world().get::<Levels>(part).unwrap().state();
            assert_eq!(shown, (2, 3), "layers on the camera of order {layered}");
        }
    }
    /// Figures in windows stand far below the scene, and their parts hang on
    /// bones, which hang on them.
    #[test]
    fn what_hangs_on_a_figure_in_a_window_stays_full() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), DetailPlugin));
        let window = Viewport {
            physical_size: UVec2::new(1920, 1080),
            ..default()
        };
        app.world_mut().spawn((
            Camera3d::default(),
            Camera {
                viewport: Some(window),
                ..default()
            },
            GlobalTransform::default(),
        ));
        let below = GlobalTransform::from_xyz(0.0, -3000.0, 0.0);
        let part = |app: &mut App, on: Entity| {
            let levels = Levels::new(vec![default(); 3]).unwrap();
            let part = (below, levels, Mesh3d::default(), ChildOf(on));
            app.world_mut().spawn(part).id()
        };
        let figure = app.world_mut().spawn(AlwaysFull).id();
        let bone = app.world_mut().spawn(ChildOf(figure)).id();
        let soldier = app.world_mut().spawn_empty().id();
        let held = part(&mut app, figure);
        let worn = part(&mut app, bone);
        let other = part(&mut app, soldier);
        // Twice, so that what was chosen once stays chosen.
        for _ in 0..2 {
            app.update();
            let shown = |part| app.world().get::<Levels>(part).unwrap().state().0;
            assert_eq!([held, worn, other].map(shown), [0, 0, 2]);
        }
    }

    #[test]
    fn far_things_are_simpler() {
        assert_eq!(level(0.5, 0), 0);
        assert_eq!(level(1.5, 0), 1);
        assert_eq!(level(100.0, 0), 4);
        assert_eq!(level(0.5, 4), 0);
        // Just inside a border, whatever is shown stays.
        assert_eq!(level(1.98, 1), 1);
        assert_eq!(level(1.98, 2), 2);
        assert!(Levels::new(vec![Handle::default()]).is_none());
    }

    /// The soldiers of section 7: the last one before each change and the first
    /// one after it. The distance to the hand is half a meter off at most.
    #[test]
    fn levels_change_where_they_did_in_the_original() {
        type Seen = [Option<(f32, f32)>; 4];
        let rows: [(f32, f32, f32, f32, Seen); 5] = [
            (
                1024.0,
                768.0,
                0.0,
                75.0,
                [
                    Some((7.6, 8.1)),
                    Some((14.4, 15.4)),
                    Some((29.0, 30.8)),
                    Some((59.3, 63.2)),
                ],
            ),
            (
                1024.0,
                768.0,
                0.0,
                40.0,
                [None, None, Some((39.2, 41.5)), Some((81.8, 87.3))],
            ),
            (
                1024.0,
                768.0,
                0.5,
                75.0,
                [Some((8.6, 9.2)), Some((16.6, 17.7)), None, None],
            ),
            (
                1024.0,
                768.0,
                0.5,
                40.0,
                [Some((11.9, 12.7)), Some((23.2, 24.8)), None, None],
            ),
            (
                1280.0,
                960.0,
                1.0,
                75.0,
                [
                    Some((10.6, 11.3)),
                    Some((21.7, 23.2)),
                    Some((41.5, 44.1)),
                    Some((87.3, 93.2)),
                ],
            ),
        ];
        for (width, height, detail, view, seen) in rows {
            let full = distance(Vec2::new(width, height), f32::to_radians(view), detail);
            for (from, seen) in FROM.into_iter().zip(seen) {
                let Some((before, after)) = seen else {
                    continue;
                };
                let change = from * full;
                assert!(
                    change > before - 0.5 && change < after + 0.5,
                    "{width} {detail} {view}: {change} not from {before} to {after}"
                );
            }
        }
    }
}
