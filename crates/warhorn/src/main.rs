//! The game client: it plays a module, and shows models, scenes, troops,
//! battles and the screens of the interface on their own.

mod battle;
mod capture;
mod console;
mod din;
mod display;
mod effects;
mod hand;
mod keys;
mod map;
mod play;
mod portrait;
mod saves;
mod scene_mouse;
mod settings;
mod stage;
#[cfg(test)]
mod testing;
mod ui;
mod view_mesh;
mod view_particle;
mod view_scene;
mod view_troop;
mod walk;

use std::error::Error;
use std::io::{IsTerminal, Read};
use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::window::WindowResolution;
use clap::{Parser, Subcommand};
use warhorn_data::Resources;
use warhorn_mission::Catalog;
use warhorn_mission::outfit::find_troop;
use warhorn_mission::props::Campaign;
use warhorn_mission::sky::TimeOfDay;
use warhorn_render::Library;
use warhorn_render::particles::Particles;
use warhorn_ui::HudPlugin;
use warhorn_vfs::{DISCLAIMER, ENGINE_NAME, GameDir};

use crate::console::ConsolePlugin;
use crate::stage::WeatherOptions;

#[derive(Parser)]
#[command(version, about, after_help = DISCLAIMER)]
struct Args {
    /// The Warband folder. Defaults to WARBAND_DIR, then to the Steam copy.
    #[arg(long, global = true, value_name = "PATH")]
    game_dir: Option<PathBuf>,

    /// The module whose resources are used.
    #[arg(long, global = true, default_value = "Native")]
    module: String,

    /// Save a picture of the window to this PNG file, then exit.
    #[arg(long, global = true, value_name = "FILE")]
    screenshot: Option<PathBuf>,

    /// Take the picture after this many seconds
    #[arg(long, global = true, value_name = "SECONDS", default_value_t = 4.0)]
    after: f32,

    /// Move the mouse and press keys by this script, then exit. The steps are
    /// at=X,Y (parts of the window), click, down, up, key=I, hold=Control,
    /// free=Control, wheel=1, wait=SECONDS and shot=FILE
    #[arg(long, global = true, value_name = "STEPS")]
    hand: Option<hand::Script>,

    /// How loud it is. Pictures are taken in silence
    #[arg(long, global = true, value_name = "PERCENT", default_value_t = 60)]
    volume: u8,

    /// Open the window on this display, counted from 1
    #[arg(long, global = true, value_name = "NUMBER")]
    display: Option<usize>,

    /// Open a window of this size, such as 1280x960
    #[arg(long, global = true, value_name = "SIZE", value_parser = display::size)]
    window_size: Option<UVec2>,

    /// Run these commands of the console, separated by semicolons. `help`
    /// lists them; with `quit` at the end nobody needs to play
    #[arg(long, global = true, value_name = "COMMANDS")]
    console: Option<String>,

    /// Without one it plays
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Play a module. The mouse chooses in menus and on the map; in scenes WASD
    /// and the mouse move, F talks and opens doors, Tab leaves, I opens the
    /// inventory. On the map P, I, C and N open the windows. Escape opens the
    /// menu with the saved games
    Play(play::Options),
    /// Look at game assets
    #[command(subcommand)]
    View(View),
    /// Walk around in a scene. WASD and the mouse, Space jumps, Caps Lock
    /// walks slowly, F opens doors and gets on the horse, R switches between
    /// the eyes and the shoulder, Escape frees the mouse
    Walk(Walk),
    /// Fight a battle. WASD and the mouse move, the left button strikes and the
    /// right one guards: move the mouse to choose the side. The wheel changes
    /// weapons, the number keys choose a group and open its orders, F1-F7 choose
    /// one, R switches the view
    Battle(battle::Options),
    /// Show a menu, a conversation or a presentation. Click or press 1-9;
    /// Escape closes
    Ui(ui::Options),
    /// Travel over the campaign map. Click a place or a party to go there, hold
    /// Space to wait, WASD moves the view, the right button turns it, the wheel
    /// zooms; Escape closes
    Map(map::Options),
}

#[derive(clap::Args)]
struct Walk {
    /// Such as town_1_center
    scene: String,
    /// Start at this entry point
    #[arg(long)]
    entry: Option<u32>,
    /// Who walks: `trp_knight` or just `knight`
    #[arg(long, default_value = "swadian_militia")]
    troop: String,
    /// Chooses the equipment
    #[arg(long, default_value_t = 1)]
    seed: u32,
    /// Start on the horse, where there is a place for it
    #[arg(long)]
    mounted: bool,
    /// Go there at night
    #[arg(long)]
    night: bool,
    /// Start with the view out of the eyes
    #[arg(long)]
    first_person: bool,
    /// Keep going forward, for pictures
    #[arg(long)]
    forward: bool,
    #[command(flatten)]
    weather: WeatherOptions,
}

#[derive(Subcommand)]
enum View {
    /// Show a model. L switches the level of detail, B the collision body,
    /// left and right arrows go to the neighboring mesh
    Mesh {
        name: String,
        /// Start with the collision body shown
        #[arg(long)]
        body: bool,
    },
    /// Open every mesh once to check that it can be drawn, then exit
    AllMeshes,
    /// Walk around a scene. G shows entry points
    Scene {
        name: String,
        /// Start at this entry point
        #[arg(long)]
        entry: Option<u32>,
        /// Show it at night
        #[arg(long, conflicts_with = "sunset")]
        night: bool,
        /// Show it at sunset
        #[arg(long)]
        sunset: bool,
        #[command(flatten)]
        weather: WeatherOptions,
    },
    /// Show particles, such as those of a fire. Left and right go through all
    /// kinds of them
    Particle {
        /// `psys_torch_fire` or just `torch_fire`
        id: String,
    },
    /// Open every scene of the module once, then exit
    AllScenes,
    /// Show a troop. Left and right go through the actions, N picks other
    /// equipment, space stops the movement
    Troop {
        /// `trp_knight` or just `knight`
        id: String,
        /// An action from actions.txt, such as walk_forward or ride_2
        #[arg(long)]
        action: Option<String>,
        /// Chooses the equipment
        #[arg(long, default_value_t = 1)]
        seed: u32,
        /// Stop at this moment of the action, from 0 to 1
        #[arg(long, value_name = "MOMENT")]
        at: Option<f32>,
        /// Leave the horse out
        #[arg(long)]
        on_foot: bool,
    },
    /// Dress and animate every troop of the module once, then exit
    AllTroops,
}

fn main() -> AppExit {
    let mut args = Args::parse();
    // That is how it starts from the desktop.
    let is_bare = args.command.is_none();
    if is_bare {
        args = Args::parse_from(std::env::args_os().chain(["play".into()]));
    }
    match run(args) {
        Ok(exit) => exit,
        Err(error) => {
            eprintln!("error: {error}");
            if is_bare {
                stay();
            }
            AppExit::error()
        }
    }
}

/// Keeps a window of its own open until somebody has read the error in it.
fn stay() {
    let mut input = std::io::stdin();
    if input.is_terminal() {
        eprintln!("{DISCLAIMER}\nPress Enter to close.");
        let _ = input.read(&mut [0]);
    }
}

fn run(args: Args) -> Result<AppExit, Box<dyn Error>> {
    let mut app = App::new();
    let command = args.command.ok_or("what should it do? See --help")?;

    let game = GameDir::discover(args.game_dir.as_deref())?;
    let module = match &command {
        Command::Play(options) => options.module(&args.module),
        _ => &args.module,
    };
    let data = Resources::load(&game, module)?;
    for warning in &data.warnings {
        eprintln!("warning: {warning}");
    }
    let mut size = args.window_size;
    if let Command::Play(options) = &command {
        let settings = options.settings(&game)?;
        size = size.or(settings.window_size());
        app.insert_resource(settings);
    }
    add_window(&mut app, args.display, size);
    app.add_plugins(warhorn_render::camera::FreeCameraPlugin);
    let console = ConsolePlugin {
        commands: args.console,
    };
    // Commands may ask for sounds, pictures do not need them.
    let silent = args.screenshot.is_some() || args.hand.is_some();
    let free_mouse = silent || console.is_alone();
    app.add_plugins(console);
    if let Some(script) = args.hand {
        app.add_plugins(hand::HandPlugin(script));
    }
    let volume = (!silent && args.volume > 0).then(|| f32::from(args.volume.min(100)) / 100.0);
    if let Some(path) = args.screenshot {
        app.add_plugins(capture::CapturePlugin {
            path,
            after: args.after,
        });
    }
    let view = match command {
        Command::View(view) => view,
        Command::Ui(options) => {
            let window = ui::prepare(&game, &args.module, &options)?;
            let module = window.session.machine.host.module.clone();
            effects::add(&mut app, &game, &data, &module, volume);
            app.insert_resource(window);
            app.insert_resource(Library::new(game, data));
            app.add_plugins(ui::UiViewPlugin {
                all_menus: options.is_all_menus(),
            });
            return Ok(app.run());
        }
        Command::Play(options) => {
            let prepared = play::prepare(&game, &args.module, &options)?;
            let mut settings = app.world_mut().resource_mut::<settings::Settings>();
            settings.limit_battle_size(&prepared.catalog.module);
            effects::add(&mut app, &game, &data, &prepared.catalog.module, volume);
            app.insert_resource(prepared.style);
            app.insert_resource(prepared.window);
            app.insert_resource(prepared.play);
            app.insert_resource(prepared.campaign);
            app.insert_resource(prepared.catalog);
            app.insert_resource(Library::new(game, data));
            app.add_plugins((play::PlayPlugin { free_mouse }, HudPlugin));
            return Ok(app.run());
        }
        Command::Map(options) => {
            let window = map::prepare(&game, &args.module, &options)?;
            let module = window.session.machine.host.module.clone();
            effects::add(&mut app, &game, &data, &module, volume);
            app.insert_resource(window);
            app.insert_resource(Library::new(game, data));
            app.add_plugins(map::MapPlugin {
                distance: options.distance,
            });
            return Ok(app.run());
        }
        Command::Battle(options) => {
            let catalog = load_catalog(&game, &args.module)?;
            let plugin = battle::prepare(&catalog, &game, &options, free_mouse)?;
            effects::add(&mut app, &game, &data, &catalog.module, volume);
            app.insert_resource(Campaign::new(catalog.module.clone(), false));
            app.insert_resource(ui::style(&game, &catalog.module)?);
            app.insert_resource(catalog);
            app.insert_resource(Library::new(game, data));
            app.add_plugins((plugin, HudPlugin));
            return Ok(app.run());
        }
        Command::Walk(walk) => {
            let catalog = load_catalog(&game, &args.module)?;
            let module = &catalog.module;
            let scene = (catalog.scene(&walk.scene))
                .ok_or_else(|| format!("{} has no scene {:?}", module.name, walk.scene))?;
            let troop = find_troop(module, &walk.troop)
                .ok_or_else(|| format!("{} has no troop {:?}", module.name, walk.troop))?;
            effects::add(&mut app, &game, &data, module, volume);
            app.insert_resource(Campaign::new(module.clone(), walk.night));
            app.insert_resource(catalog);
            app.insert_resource(Library::new(game, data));
            app.add_plugins(walk::WalkPlugin {
                scene,
                troop,
                free_mouse,
                entry: walk.entry,
                seed: walk.seed,
                mounted: walk.mounted,
                night: walk.night,
                first_person: walk.first_person,
                forward: walk.forward,
                weather: walk.weather.weather(),
            });
            return Ok(app.run());
        }
    };
    match view {
        View::Mesh { name, body } => {
            if data.model(&name, 0).is_empty() {
                return Err(format!("there is no mesh called {name:?}").into());
            }
            app.add_plugins(view_mesh::ViewMeshPlugin { name, body });
        }
        View::AllMeshes => {
            app.add_plugins(view_mesh::AllMeshesPlugin);
        }
        View::Scene {
            name,
            entry,
            night,
            sunset,
            weather,
        } => {
            let time = match (night, sunset) {
                (true, _) => TimeOfDay::Night,
                (_, true) => TimeOfDay::Sunset,
                _ => TimeOfDay::Day,
            };
            let catalog = load_catalog(&game, &args.module)?;
            effects::add(&mut app, &game, &data, &catalog.module, volume);
            app.insert_resource(catalog);
            app.add_plugins(view_scene::ViewScenePlugin {
                name,
                entry,
                time,
                weather: weather.weather(),
            });
        }
        View::Particle { id } => {
            let module = Arc::new(warhorn_data::module::load(&game, &args.module)?);
            let system = Particles::new(&module.particle_systems).find(&id);
            let system =
                system.ok_or_else(|| format!("{} has no particles {id:?}", module.name))?;
            effects::add(&mut app, &game, &data, &module, None);
            app.add_plugins(view_particle::ViewParticlePlugin { system });
        }
        View::AllScenes => {
            app.insert_resource(load_catalog(&game, &args.module)?);
            app.add_plugins(view_scene::AllScenesPlugin);
        }
        View::Troop {
            id,
            action,
            seed,
            at,
            on_foot,
        } => {
            let module = warhorn_data::module::load(&game, &args.module)?;
            let roster = view_troop::Roster(module.into());
            let troop = (roster.find(&id))
                .ok_or_else(|| format!("{} has no troop {id:?}", roster.0.name))?;
            if let Some(name) = &action
                && !(roster.0.actions.iter()).any(|a| a.name.eq_ignore_ascii_case(name))
            {
                return Err(format!("{} has no action {name:?}", roster.0.name).into());
            }
            app.insert_resource(roster);
            app.add_plugins(view_troop::ViewTroopPlugin {
                troop,
                action,
                seed,
                at,
                on_foot,
            });
        }
        View::AllTroops => {
            let module = warhorn_data::module::load(&game, &args.module)?;
            app.insert_resource(view_troop::Roster(module.into()));
            app.add_plugins(view_troop::AllTroopsPlugin);
        }
    }
    app.insert_resource(Library::new(game, data));
    Ok(app.run())
}

fn load_catalog(game: &GameDir, module: &str) -> Result<Catalog, Box<dyn Error>> {
    let noise = warhorn_data::noise(game)?;
    Ok(Catalog::new(
        warhorn_data::module::load(game, module)?,
        noise,
    ))
}

/// The game slows down below 15 pictures per second.
const LONGEST_FRAME: std::time::Duration = std::time::Duration::from_millis(67);

fn add_window(app: &mut App, display: Option<usize>, size: Option<UVec2>) {
    let mut window = Window {
        title: ENGINE_NAME.into(),
        ..default()
    };
    if let Some(size) = size {
        window.resolution = WindowResolution::new(size.x, size.y).with_scale_factor_override(1.0);
    }
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(window),
        ..default()
    }));
    // A frame that takes longer than this lets less time pass. Otherwise a
    // battle that is too large would have to catch up in every frame, and each
    // would take longer than the one before.
    let mut time = app.world_mut().resource_mut::<Time<Virtual>>();
    time.set_max_delta(LONGEST_FRAME);
    if let Some(number) = display {
        app.add_plugins(display::DisplayPlugin(number));
    }
}
