//! Checks and inspects Warband data without opening a window.

mod brf_show;
mod check;
mod code;
mod module;
mod reference;
mod script;
mod sim;
mod terrain;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use warhorn_vfs::{DISCLAIMER, ENGINE_NAME, GameDir, count_by_extension};

#[derive(Parser)]
#[command(version, about, after_help = DISCLAIMER)]
struct Args {
    /// The Warband folder. Defaults to WARBAND_DIR, then to the Steam copy.
    #[arg(long, global = true, value_name = "PATH")]
    game_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Find the game and describe what is installed
    Doctor,
    /// Check that game files can be read
    #[command(subcommand)]
    Check(CheckCommand),
    /// Look inside BRF files
    #[command(subcommand)]
    Brf(BrfCommand),
    /// Generate the terrain of a scene and describe it
    Terrain {
        /// A terrain code or the name of a scene
        name: String,
        #[arg(long, default_value = "Native")]
        module: String,
    },
    /// Look inside module data
    #[command(subcommand)]
    Show(ShowCommand),
    /// Run module scripts without a window
    #[command(subcommand)]
    Script(ScriptCommand),
    /// Let a new campaign run without a window
    Sim {
        #[arg(long, default_value = "Native")]
        module: String,
        #[arg(long, default_value_t = 100)]
        days: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Show the messages for the player
        #[arg(long)]
        messages: bool,
        /// List every unknown operation and error
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
enum ScriptCommand {
    /// Run a script on a new campaign and report what it could not do
    Run {
        module: String,
        /// The name of a script, such as `game_start`
        script: String,
        /// Numbers to pass to the script
        #[arg(allow_negative_numbers = true)]
        parameters: Vec<i64>,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Let campaign time pass afterwards, so that triggers run
        #[arg(long, default_value_t = 0.0)]
        hours: f64,
        /// Show the messages for the player
        #[arg(long)]
        messages: bool,
        /// List every unknown operation and error
        #[arg(long)]
        all: bool,
    },
    /// Make a module that asks the original game how its scripts behave
    Reference {
        /// Where to put it. Never inside the game
        output: PathBuf,
        /// Measure how much blows and arrows hurt
        #[arg(long)]
        blows: bool,
        /// Ask who is infantry, an archer or cavalry
        #[arg(long, conflicts_with = "blows")]
        classes: bool,
        /// Measure the rules that modders took from the code of the game
        #[arg(long, conflicts_with_all = ["blows", "classes"])]
        formulas: bool,
        /// Measure these rules for the player, and how speed makes damage
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas"])]
        player: bool,
        /// Measure at what distance simpler meshes are shown
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas", "player"])]
        levels: bool,
        /// Measure blows from galloping horses and what was left open
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas", "player", "levels"])]
        riders: bool,
        /// Measure what soldiers take from what they own
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas", "player", "levels", "riders"])]
        outfits: bool,
        /// Measure events, props, blocks, and how far riders turn
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas", "player", "levels", "riders", "outfits"])]
        events: bool,
        /// Show sheathed items, bars, a page for the mouse, and blows that crush
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas", "player", "levels", "riders", "outfits", "events"])]
        looks: bool,
        /// Measure limits of riders for blows and blocks, and crushing in motion
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas", "player", "levels", "riders", "outfits", "events", "looks"])]
        rest: bool,
        /// Measure kicks, things on the ground, and blocks after a blow
        #[arg(long, conflicts_with_all = ["blows", "classes", "formulas", "player", "levels", "riders", "outfits", "events", "looks", "rest"])]
        hands: bool,
    },
    /// Compare the log of that module with our answers
    Compare {
        /// The `rgl_log.txt` of the game. Without it, only our answers are shown
        log: Option<PathBuf>,
    },
    /// Count which operations modules use and how many are implemented
    Coverage {
        /// Defaults to every installed module
        modules: Vec<String>,
        /// List every operation with its number, name, uses and status
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
enum ShowCommand {
    /// Show scripts, menus, conversations, missions and presentations as code
    Code {
        /// A part of the name, such as `town_trade`, or `=menu_town` for exactly that
        name: String,
        #[arg(long, default_value = "Native")]
        module: String,
    },
    /// Show a troop, given as `trp_knight` or just `knight`
    Troop {
        id: String,
        #[arg(long, default_value = "Native")]
        module: String,
        /// A language folder such as `ru` or `de`
        #[arg(long, default_value = "en")]
        language: String,
    },
}

#[derive(Subcommand)]
enum CheckCommand {
    /// Read every data file of a module and report broken references
    Module {
        name: String,
        /// List every broken reference
        #[arg(long)]
        all: bool,
    },
    /// Compare generated heights with the AI meshes of scenes
    Terrain {
        #[arg(default_value = "Native")]
        module: String,
        /// List matching scenes too
        #[arg(long)]
        all: bool,
    },
    /// Read every BRF, SCO and DDS file to the end
    Resources {
        /// Also list data that can be read but contradicts itself
        #[arg(long)]
        problems: bool,
    },
}

#[derive(Subcommand)]
enum BrfCommand {
    /// Show a BRF file, or every record with the given name
    Show {
        /// A file name such as `helmets`, or a record name such as a mesh
        name: String,
    },
}

type Outcome = Result<bool, Box<dyn Error>>;

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Returns whether everything that was checked is fine.
fn run(args: &Args) -> Outcome {
    let game = GameDir::discover(args.game_dir.as_deref())?;
    match &args.command {
        Command::Doctor => doctor(&game),
        Command::Check(CheckCommand::Resources { problems }) => check::resources(&game, *problems),
        Command::Check(CheckCommand::Module { name, all }) => module::check(&game, name, *all),
        Command::Check(CheckCommand::Terrain { module, all }) => {
            terrain::check(&game, module, *all)
        }
        Command::Terrain { name, module } => terrain::show(&game, module, name),
        Command::Show(ShowCommand::Troop {
            id,
            module,
            language,
        }) => module::show_troop(&game, module, id, language),
        Command::Show(ShowCommand::Code { name, module }) => code::show(&game, module, name),
        Command::Brf(BrfCommand::Show { name }) => brf_show::show(&game, name),
        Command::Sim {
            module,
            days,
            seed,
            messages,
            all,
        } => sim::run(
            &game,
            &sim::Options {
                module,
                days: *days,
                seed: *seed,
                messages: *messages,
                all: *all,
            },
        ),
        Command::Script(ScriptCommand::Run {
            module,
            script,
            parameters,
            seed,
            hours,
            messages,
            all,
        }) => script::run(
            &game,
            &script::Options {
                module,
                script,
                parameters,
                seed: *seed,
                hours: *hours,
                messages: *messages,
                all: *all,
            },
        ),
        Command::Script(ScriptCommand::Reference {
            output,
            blows,
            classes,
            formulas,
            player,
            levels,
            riders,
            outfits,
            events,
            looks,
            rest,
            hands,
        }) => {
            let about = match (blows, classes, formulas) {
                (true, ..) => reference::About::Blows,
                (_, true, _) => reference::About::Classes,
                (.., true) => reference::About::Formulas,
                _ if *player => reference::About::Player,
                _ if *levels => reference::About::Levels,
                _ if *riders => reference::About::Riders,
                _ if *outfits => reference::About::Outfits,
                _ if *events => reference::About::Events,
                _ if *looks => reference::About::Looks,
                _ if *rest => reference::About::Rest,
                _ if *hands => reference::About::Hands,
                _ => reference::About::Scripts,
            };
            reference::make(&game, output, about)
        }
        Command::Script(ScriptCommand::Compare { log }) => {
            reference::compare(&game, log.as_deref())
        }
        Command::Script(ScriptCommand::Coverage { modules, all }) => {
            script::coverage(&game, modules, *all)
        }
    }
}

fn doctor(game: &GameDir) -> Outcome {
    let files = game.files()?;
    println!("{ENGINE_NAME} {}", env!("CARGO_PKG_VERSION"));
    println!("{DISCLAIMER}\n");
    println!("Game folder  {} ({})", game.root().display(), game.source());
    println!(
        "Version      {}",
        game.version().as_deref().unwrap_or("unknown")
    );
    println!("Modules      {}", game.modules()?.join(", "));
    println!("Files        {}", files.len());

    let mut counts: Vec<_> = count_by_extension(&files).into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (extension, count) in counts {
        let label = match extension.as_str() {
            "" => "(none)".to_owned(),
            other => format!(".{other}"),
        };
        println!("  {label:<10} {count:>5}");
    }
    Ok(true)
}
