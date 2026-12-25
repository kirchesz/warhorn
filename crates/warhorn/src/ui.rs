//! `ui`: menus, conversations and presentations.

use std::error::Error;
use std::sync::Arc;

use bevy::prelude::*;
use warhorn_data::{Font, Module, Translation};
use warhorn_ui::{Session, Style, UiPlugin, WindowUi};
use warhorn_vfs::GameDir;
use warhorn_world::campaign;

use crate::portrait::PortraitPlugin;

/// Frames each menu stays on screen in `all-menus`.
const FRAMES_PER_MENU: u32 = 3;

#[derive(clap::Subcommand)]
pub enum Ui {
    /// A game menu, such as start_game_0
    Menu { id: String },
    /// A conversation with a troop, or from a line of the dialogs
    Dialog { id: String },
    /// A presentation, such as banner_selection
    Presentation { id: String },
    /// Open every menu of the module once, then exit
    AllMenus,
}

#[derive(clap::Args)]
pub struct Options {
    /// The language of the text, such as ru
    #[arg(long, global = true, default_value = "en")]
    language: String,
    /// Take these choices before the window opens, counted from 0
    #[arg(long, global = true, value_delimiter = ',', value_name = "N,N,...")]
    pick: Vec<usize>,
    #[command(subcommand)]
    screen: Ui,
}

impl Options {
    pub fn is_all_menus(&self) -> bool {
        matches!(self.screen, Ui::AllMenus)
    }
}

/// How the words over the scenes of a module look.
pub fn style(game: &GameDir, module: &Module) -> Result<Style, Box<dyn Error>> {
    Ok(Style::new(module, Font::load(game, &module.name)?))
}

/// A new campaign in a language, and the font of the module.
pub fn begin(
    game: &GameDir,
    module: &str,
    language: &str,
    seed: u64,
) -> Result<WindowUi, Box<dyn Error>> {
    let mut loaded = warhorn_data::module::load(game, module)?;
    let translation = Translation::load(game, &loaded.name, language)?;
    if translation.is_empty() && !language.eq_ignore_ascii_case("en") {
        eprintln!(
            "warning: {} has no {language:?} translation; showing English",
            loaded.name
        );
    }
    loaded.translate(&translation);
    let font = Font::load(game, &loaded.name)?;
    let mut machine = campaign(Arc::new(loaded), seed);
    if let Some(script) = machine.program.script("game_start") {
        machine.call(script, &[]);
    }
    let session = Session::new(machine);
    Ok(WindowUi { session, font })
}

/// The session and the font for the chosen screen.
pub fn prepare(
    game: &GameDir,
    module: &str,
    options: &Options,
) -> Result<WindowUi, Box<dyn Error>> {
    let mut window = begin(game, module, &options.language, 1)?;
    let session = &mut window.session;
    match &options.screen {
        Ui::Menu { id } => session.open_menu(id)?,
        Ui::Dialog { id } => session.open_dialog(id)?,
        Ui::Presentation { id } => session.open_presentation(id)?,
        Ui::AllMenus => {}
    }
    for &pick in &options.pick {
        session.pick(pick);
    }
    Ok(window)
}

pub struct UiViewPlugin {
    pub all_menus: bool,
}

impl Plugin for UiViewPlugin {
    fn build(&self, app: &mut App) {
        crate::keys::hear(app);
        app.add_plugins((PortraitPlugin, UiPlugin))
            .add_systems(Startup, setup);
        if self.all_menus {
            app.add_systems(Update, all_menus);
        }
    }
}

fn setup(mut commands: Commands, mut ambient: ResMut<GlobalAmbientLight>) {
    ambient.brightness = 1000.0;
    // Nothing is in front of this camera; it only paints the background.
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.02, 0.02, 0.025)),
            ..default()
        },
    ));
}

fn all_menus(
    mut ui: ResMut<WindowUi>,
    mut frames: Local<u32>,
    mut opened: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let count = ui.session.machine.host.module.menus.len() as u32;
    if frames.is_multiple_of(FRAMES_PER_MENU) {
        let index = *frames / FRAMES_PER_MENU;
        if index < count {
            *opened += u32::from(ui.session.preview_menu(index as usize));
        } else {
            println!(
                "{count} menus: {} show themselves, the rest move on as they open",
                *opened
            );
            exit.write(AppExit::Success);
        }
    }
    *frames += 1;
}
