//! Draws the canvas of a session and turns the mouse and the number keys into
//! actions.

use bevy::asset::RenderAssetUsages;
use bevy::camera::{CameraMainTextureUsages, CameraOutputMode, ScalingMode};
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseWheel;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{
    BlendState, Extent3d, TextureDimension, TextureFormat, TextureUsages,
};
use bevy::window::PrimaryWindow;
use warhorn_data::{Font, Module};
use warhorn_formats::dds::Dds;
use warhorn_render::Library;
use warhorn_world::PLAYER;
use warhorn_world::windows;

use crate::atlas;
use crate::canvas::{Canvas, FIGURES, Picture, Piece};
use crate::desk::Press;
use crate::hud::{Hud, draw_hud};
use crate::layout::draw;
use crate::markup::Markup;
use crate::options::Turn;
use crate::session::{Action, Screen, Session, Wish};
use crate::stain::{Stain, StainPlugin, mixing};

/// The texture of the font.
const FONT_TEXTURE: &str = "font";
const NOTE_SECONDS: f32 = 4.0;

pub struct UiPlugin;

/// The session and its font.
#[derive(Resource)]
pub struct WindowUi {
    pub session: Session,
    pub font: Font,
}

/// What is on the screen now.
#[derive(Resource, Default)]
pub struct Shown(pub Canvas);

#[derive(Component, Clone)]
struct Drawn;

#[derive(Component)]
struct UiCamera;

/// The pictures of the figures in the windows. Whoever has the characters
/// paints them.
#[derive(Resource, Default)]
pub struct Figures(pub [Handle<Image>; FIGURES]);

/// The atlas of the font for light letters and for dark ones, once they are
/// needed.
#[derive(Resource, Default)]
struct Letters([Option<Handle<Image>>; 2]);

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<SheetPlugin>() {
            app.add_plugins(SheetPlugin);
        }
        app.init_resource::<Shown>()
            .init_resource::<Figures>()
            .add_systems(Update, (input, write, pass_time, paint).chain());
    }
}

/// The flat camera that everything of this crate is drawn with.
struct SheetPlugin;

impl Plugin for SheetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(StainPlugin)
            .init_resource::<Letters>()
            .add_systems(Startup, setup);
    }
}

/// How the words over a scene look.
#[derive(Resource)]
pub struct Style {
    font: Font,
    markup: Markup,
    words: std::collections::HashMap<String, String>,
    /// The mesh resources that presentations name.
    resources: Vec<String>,
}

impl Style {
    pub fn new(module: &Module, font: Font) -> Self {
        Self {
            font,
            markup: Markup::new(&module.game_variables),
            words: module.interface.clone(),
            resources: module
                .mesh_resources
                .iter()
                .map(|m| m.mesh.clone())
                .collect(),
        }
    }
}

impl Style {
    /// What [`Hud`] looks like, for whoever has to know what is where.
    pub fn canvas(&self, hud: &Hud, library: &Library) -> Canvas {
        let Self {
            font,
            markup,
            words,
            resources,
        } = self;
        draw_hud(hud, font, &library.data, markup, words, resources)
    }
}

/// Draws [`Hud`] over a scene. Needs a [`Style`].
pub struct HudPlugin;

#[derive(Component, Clone)]
struct HudPart;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<SheetPlugin>() {
            app.add_plugins(SheetPlugin);
        }
        app.init_resource::<Hud>()
            .add_systems(PostUpdate, paint_hud.run_if(resource_changed::<Hud>));
    }
}

fn setup(mut commands: Commands) {
    // The original stretches its screen over any window.
    let projection = Projection::Orthographic(OrthographicProjection {
        scaling_mode: ScalingMode::Fixed {
            width: 1.0,
            height: 0.75,
        },
        ..OrthographicProjection::default_2d()
    });
    commands.spawn((
        Camera2d,
        Camera {
            // Over whatever is drawn in 3D, the portrait too.
            order: 2,
            // A sheet of its own, which is then laid over the rest.
            clear_color: ClearColorConfig::Custom(Color::NONE),
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            ..default()
        },
        // Cameras that ask for the same usages would share one texture.
        CameraMainTextureUsages::default().with(TextureUsages::COPY_DST),
        projection,
        Transform::from_xyz(0.5, 0.375, 100.0),
        UiCamera,
    ));
}

/// Pixels of the window in one unit of the screen.
fn fit(window: &Window) -> Vec2 {
    window.size() / Vec2::new(1.0, 0.75)
}
/// The pixel of the window under a point of the screen.
pub fn to_window(window: &Window, [x, y]: [f32; 2]) -> Vec2 {
    Vec2::new(x, 0.75 - y) * fit(window)
}

/// The point of the screen at a pixel of the window.
pub fn to_screen(window: &Window, pixel: Vec2) -> [f32; 2] {
    let point = pixel / fit(window);
    [point.x, 0.75 - point.y]
}

fn pointer(window: &Window, camera: &Camera, transform: &GlobalTransform) -> Option<[f32; 2]> {
    let cursor = window.cursor_position()?;
    let point = camera.viewport_to_world_2d(transform, cursor).ok()?;
    Some(point.to_array())
}

const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// What the keys open on the map.
fn shortcut(session: &Session, keys: &ButtonInput<KeyCode>) -> Option<Action> {
    if !session.questions.is_empty() {
        let yes = keys.any_just_pressed([KeyCode::Enter, KeyCode::KeyY]);
        let no = keys.just_pressed(KeyCode::KeyN);
        return (yes || no).then_some(Action::Answer(yes));
    }
    match &session.screen {
        Screen::Map(_) => {}
        Screen::Window(_) if session.is_naming() => {
            let closes = keys.just_pressed(KeyCode::Enter);
            return closes.then_some(Action::Press(Press::Close));
        }
        Screen::Window(_) => {
            let closes = keys.any_just_pressed([KeyCode::Tab, KeyCode::KeyI]);
            return closes.then_some(Action::Press(Press::Close));
        }
        _ => return None,
    }
    let opens: [_; 5] = [
        (KeyCode::KeyP, windows::Window::Party),
        (KeyCode::KeyI, windows::Window::Bags(PLAYER)),
        (KeyCode::KeyC, windows::Window::Character(PLAYER)),
        (KeyCode::KeyN, windows::Window::Notes(None)),
        // The key that Native tells about.
        (KeyCode::KeyQ, windows::Window::Notes(None)),
    ];
    let found = opens.into_iter().find(|(key, _)| keys.just_pressed(*key));
    found.map(|(_, window)| Action::Look(window))
}

/// What the left button holds.
#[derive(Default)]
enum Hold {
    #[default]
    Nothing,
    /// An item that was picked up with this press.
    Item(Action),
    /// The bar beside a list.
    Bar(usize),
    /// The handle of a slider, and where it was last.
    Slide(usize, Option<Turn>),
}

/// Moves the handle of a slider with the mouse.
fn slide(
    shown: &Canvas,
    point: Option<[f32; 2]>,
    hold: &mut Hold,
    just_pressed: bool,
) -> Option<Action> {
    let [x, y] = point?;
    if just_pressed {
        let grabbed = (shown.slides.iter())
            .find(|s| (s.min[0]..=s.max[0]).contains(&x) && (s.min[1]..=s.max[1]).contains(&y));
        *hold = Hold::Slide(grabbed?.setting, None);
    }
    let Hold::Slide(setting, last) = hold else {
        return None;
    };
    let slide = shown.slides.iter().find(|s| s.setting == *setting)?;
    let turn = slide.at(x);
    if last.replace(turn) == Some(turn) {
        return None;
    }
    Some(Action::Wish(Wish::Turn(*setting, turn)))
}

/// Moves lists with the wheel and with their bars.
fn scroll(
    shown: &Canvas,
    point: Option<[f32; 2]>,
    turns: f32,
    hold: &mut Hold,
    just_pressed: bool,
) -> Option<Action> {
    let inside = |min: [f32; 2], max: [f32; 2], [x, y]: [f32; 2]| {
        (min[0]..=max[0]).contains(&x) && (min[1]..=max[1]).contains(&y)
    };
    let point = point?;
    if just_pressed {
        let grabbed = (shown.strips.iter()).find(|s| inside(s.track[0], s.track[1], point));
        if let Some(strip) = grabbed {
            *hold = Hold::Bar(strip.list);
        }
    }
    let (strip, top) = if let Hold::Bar(list) = hold {
        let strip = shown.strips.iter().find(|s| s.list == *list)?;
        let [low, high] = [strip.track[0][1], strip.track[1][1]];
        let part = ((high - point[1]) / (high - low)).clamp(0.0, 1.0);
        let step = strip.step.max(1) as f32;
        let top = (part * strip.most as f32 / step).round() * step;
        (strip, top as usize)
    } else if turns != 0.0 {
        let strip = (shown.strips.iter()).find(|s| inside(s.min, s.max, point))?;
        let by = turns.signum() * strip.step as f32;
        (strip, (strip.top as f32 - by).max(0.0) as usize)
    } else {
        return None;
    };
    let top = top.min(strip.most);
    (top != strip.top).then_some(Action::Press(Press::Scroll(strip.list, top)))
}

fn carries(session: &Session) -> bool {
    matches!(&session.screen, Screen::Window(desk) if desk.carried().is_some())
}

#[allow(clippy::too_many_arguments)]
fn input(
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<UiCamera>>,
    mut ui: ResMut<WindowUi>,
    shown: Res<Shown>,
    mut exit: MessageWriter<AppExit>,
    mut hold: Local<Hold>,
) {
    let mut action = None;
    let point = pointer(&window, camera.0, camera.1);
    // Presentations ask where it is. To say so is no reason to draw anew.
    if let Some(point) = point {
        ui.bypass_change_detection().session.machine.host.ui.mouse = point;
    }
    let turns: f32 = wheel.read().map(|w| w.y).sum();
    let just_pressed = mouse.just_pressed(MouseButton::Left);
    let under = point.and_then(|p| shown.0.at(p)).map(|area| area.action);
    let overlay = point.and_then(|p| shown.0.overlay_at(p));
    // Only a change is told, so that the screen is not drawn anew all the time.
    if matches!(ui.session.screen, Screen::Presentation) {
        if overlay != ui.session.hovered() {
            ui.session.hover(overlay);
        }
        // The numbers that presentations are told.
        let buttons = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];
        for (number, button) in (0..).zip(buttons) {
            if let Some(overlay) = overlay
                && mouse.just_pressed(button)
            {
                ui.session.press_overlay(overlay, number);
            }
        }
    }
    if just_pressed {
        *hold = Hold::Nothing;
    }
    let moved = scroll(&shown.0, point, turns, &mut hold, just_pressed);
    let moved = moved.or_else(|| slide(&shown.0, point, &mut hold, just_pressed));
    if moved.is_some() {
        action = moved;
    } else if just_pressed && !matches!(*hold, Hold::Bar(_) | Hold::Slide(..)) {
        action = under;
        if let Some(Action::Press(press)) = action
            && keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
        {
            action = Some(Action::Swift(press));
        } else if let Some(Action::Press(Press::Place(_))) = action
            && !carries(&ui.session)
        {
            *hold = Hold::Item(Action::Press(Press::LetGo));
        }
    } else if mouse.just_released(MouseButton::Left) || !mouse.pressed(MouseButton::Left) {
        // An item can be carried with the button held down.
        if let Hold::Item(from) = std::mem::take(&mut *hold)
            && under.is_some_and(|to| to != from)
        {
            action = under;
        }
    }
    let presses = action;
    if let Some(digit) = DIGITS.iter().position(|&k| keys.just_pressed(k)) {
        action = match &ui.session.screen {
            Screen::Menu(_) => Some(Action::Option(digit)),
            Screen::Talk(talk) if talk.replies.is_empty() => Some(Action::Continue),
            Screen::Talk(_) => Some(Action::Reply(digit)),
            Screen::System(choices) => choices.lines.get(digit).map(|(_, w)| Action::Wish(*w)),
            Screen::Map(_) if ui.session.popup.is_some() => Some(Action::Context(digit)),
            _ => None,
        };
    }
    let escapes = keys.just_pressed(KeyCode::Escape);
    if ui.session.plays {
        action = action.or_else(|| shortcut(&ui.session, &keys));
        if escapes {
            action = match &ui.session.screen {
                _ if !ui.session.questions.is_empty() => Some(Action::Answer(false)),
                Screen::Window(_) => Some(Action::Press(Press::Close)),
                Screen::System(choices) => (choices.lines.iter())
                    .find(|(_, wish)| matches!(wish, Wish::Continue | Wish::Menu))
                    .map(|(_, wish)| Action::Wish(*wish)),
                // Scripts look for this key themselves.
                Screen::Presentation => None,
                Screen::Map(_) if ui.session.popup.is_some() => Some(Action::Dismiss),
                _ => Some(Action::System),
            };
        }
    }
    if let Some(action) = action {
        ui.session.act(action);
        // The place that an item was taken from is where it stays when the
        // button is let go there.
        if let Hold::Item(from) = &mut *hold
            && presses == Some(action)
        {
            if carries(&ui.session) {
                *from = action;
            } else {
                *hold = Hold::Nothing;
            }
        }
    }
    if ui.session.quit || escapes && !ui.session.plays {
        exit.write(AppExit::Success);
    }
}

/// Letters for the name of a new character.
fn write(mut typed: MessageReader<KeyboardInput>, mut ui: ResMut<WindowUi>) {
    if !ui.session.is_naming() {
        typed.clear();
        return;
    }
    for key in typed.read().filter(|k| k.state.is_pressed()) {
        match &key.logical_key {
            Key::Backspace => ui.session.write(None),
            Key::Space => ui.session.write(Some(' ')),
            Key::Character(text) => {
                for letter in text
                    .chars()
                    .filter(|c| c.is_alphanumeric() || "'-.".contains(*c))
                {
                    if ui.font.has(letter) {
                        ui.session.write(Some(letter));
                    }
                }
            }
            _ => {}
        }
    }
}

fn pass_time(
    time: Res<Time>,
    mut ui: ResMut<WindowUi>,
    mut left: Local<f32>,
    mut reported: Local<f32>,
) {
    *left += time.delta_secs() * 100.0;
    let whole = left.floor();
    if whole >= 1.0 {
        *left -= whole;
        if matches!(ui.session.screen, Screen::Presentation) {
            ui.session.frame(whole as i64);
        }
    }
    // What was reported stays for a while.
    if ui.session.note.is_none() {
        *reported = 0.0;
    } else {
        *reported += time.delta_secs();
        if *reported > NOTE_SECONDS {
            ui.session.note = None;
        }
    }
}

fn font_image(library: &Library, images: &mut Assets<Image>, dark: bool) -> Option<Handle<Image>> {
    let file = library.data.texture(FONT_TEXTURE)?;
    let data = library.game.read(file).ok()?;
    let dds = Dds::parse(&data).ok()?;
    let (width, height, alpha) = atlas::alpha(&data, &dds)?;
    let (pixels, levels) = atlas::levels(width, height, alpha, dark);
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(pixels);
    Some(images.add(image))
}

fn to_mesh(piece: &Piece) -> Mesh {
    let positions: Vec<[f32; 3]> = piece.positions.iter().map(|&[x, y]| [x, y, 0.0]).collect();
    let colors: Vec<[f32; 4]> = (piece.colors.iter())
        .map(|&[r, g, b, a]| LinearRgba::from(Srgba::new(r, g, b, a)).to_f32_array())
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, piece.uvs.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(piece.indices.clone()))
}

/// Turns canvases into what the camera sees.
#[derive(SystemParam)]
struct Brush<'w, 's> {
    commands: Commands<'w, 's>,
    library: ResMut<'w, Library>,
    meshes: ResMut<'w, Assets<Mesh>>,
    images: ResMut<'w, Assets<Image>>,
    materials: ResMut<'w, Assets<ColorMaterial>>,
    stains: ResMut<'w, Assets<Stain>>,
    letters: ResMut<'w, Letters>,
}

impl Brush<'_, '_> {
    fn texture(&mut self, picture: &Picture, figures: &[Handle<Image>]) -> Option<Handle<Image>> {
        match picture {
            Picture::Plain => None,
            Picture::Font { dark } => {
                let letters = &mut self.letters.0[usize::from(*dark)];
                if letters.is_none() {
                    *letters = font_image(&self.library, &mut self.images, *dark);
                }
                letters.clone()
            }
            Picture::Figure(at) => figures.get(*at).cloned(),
            Picture::Material(name) => {
                let texture = match self.library.data.material(name) {
                    Some(material) => (material.textures.first().cloned())
                        .filter(|t| !t.is_empty() && t != "none"),
                    None => Some(name.clone()),
                };
                texture.and_then(|t| self.library.image(&t, &mut self.images))
            }
        }
    }

    fn draw(
        &mut self,
        canvas: &Canvas,
        floor: f32,
        figures: &[Handle<Image>],
        part: impl Bundle + Clone,
    ) {
        for (layer, piece) in canvas.pieces.iter().enumerate() {
            let texture = self.texture(&piece.picture, figures);
            if texture.is_none() && piece.picture != Picture::Plain {
                // White triangles would stand for a picture that is not there.
                continue;
            }
            let mixing = match &piece.picture {
                Picture::Material(name) => {
                    (self.library.data.material(name)).and_then(|m| mixing(m.flags))
                }
                _ => None,
            };
            let mut sheet = self.commands.spawn((
                Mesh2d(self.meshes.add(to_mesh(piece))),
                Transform::from_xyz(0.0, 0.0, floor + layer as f32 * 0.01),
                part.clone(),
            ));
            match (texture, mixing) {
                (Some(picture), Some(mixing)) => {
                    let stain = Stain { mixing, picture };
                    sheet.insert(MeshMaterial2d(self.stains.add(stain)));
                }
                (texture, _) => {
                    let material = ColorMaterial {
                        texture,
                        ..default()
                    };
                    sheet.insert(MeshMaterial2d(self.materials.add(material)));
                }
            }
        }
    }
}

/// When the screen was painted last.
#[derive(Default, PartialEq)]
struct Painted {
    over: Option<Option<usize>>,
    /// Where an item was carried.
    carried: Option<[f32; 2]>,
}

#[allow(clippy::too_many_arguments)]
fn paint(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<UiCamera>>,
    ui: Res<WindowUi>,
    figures: Res<Figures>,
    mut shown: ResMut<Shown>,
    mut brush: Brush,
    old: Query<Entity, With<Drawn>>,
    mut before: Local<Painted>,
) {
    let pointer = pointer(&window, camera.0, camera.1);
    let over = pointer.and_then(|p| shown.0.areas.iter().rposition(|a| a.contains(p)));
    let now = Painted {
        over: Some(over),
        carried: pointer.filter(|_| carries(&ui.session)),
    };
    // Repainted when the screen changes or the mouse moves on to another area.
    if !ui.is_changed() && !figures.is_changed() && *before == now {
        return;
    }
    *before = now;
    let aspect = window.width() / window.height().max(1.0);
    let canvas = draw(&ui.session, &ui.font, &brush.library.data, pointer, aspect);
    (old.iter()).for_each(|entity| brush.commands.entity(entity).despawn());
    brush.draw(&canvas, 0.0, &figures.0, Drawn);
    shown.0 = canvas;
}

fn paint_hud(
    hud: Res<Hud>,
    style: Option<Res<Style>>,
    mut brush: Brush,
    old: Query<Entity, With<HudPart>>,
) {
    let Some(style) = style else { return };
    let canvas = style.canvas(&hud, &brush.library);
    (old.iter()).for_each(|entity| brush.commands.entity(entity).despawn());
    // Under the screens.
    brush.draw(&canvas, -50.0, &[], HudPart);
}
