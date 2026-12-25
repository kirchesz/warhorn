# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Warhorn is an unofficial engine for Mount & Blade: Warband in Rust and Bevy. It reads the player's own copy of the game and runs its modules. The folder keeps its working name, `calradia`.

- `docs/PLAN.md` is the source of truth: the file formats, what was measured in the original, what is only an estimate, and the stages with their checks. Read the section you are about to work on, and update it when a stage changes or an estimate is confirmed.
- `docs/specs` describes how the original behaves, by topic. `docs/specs/differences.md` lists where Warhorn differs. Read `docs/clean-room.md` before you change damage, armor, blocks, speeds, missiles, equipment, faces, proficiencies, the speed of parties or level of detail: whoever writes them works from `docs/specs` and `docs/measurements` only, and must not open the modding guide, `docs/clean-room-sources.md`, `crates/warhorn_cli/src/reference` or older versions of `docs/specs`.
- `README.md` lists every command of both programs and the keys of the game.

## Rules (docs/PLAN.md, section 1)

- Everything in the repository is in English: code, comments, commit messages, documentation.
- Game files are read-only. Settings, saves and cache go to our own folder; `warhorn_vfs::OutputDir` refuses places inside the game.
- Never commit game files, parts of them, game text or shaders. `.gitignore` and CI catch the usual extensions. The only exception is `docs/gallery`.
- Code without a license is neither copied nor translated to Rust. We write from format descriptions and observed behavior.
- What is not in the files and was not measured is an estimate: say so in a comment and in the plan. Do not present it as the behavior of the original.

## Commands

On the owner's PC the linker is only on PATH after this, in every new shell:

```powershell
& 'C:\Dev\dev.ps1'; msvc-env
```

A release is packed by `tools/package.ps1` into `dist`; see the end of `README.md`.

What CI runs (Windows, without the game):

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Tests that read the real game are marked `#[ignore = "needs the game"]`, never run in CI, and must be run locally. Set `WARBAND_DIR` to the game folder first:

```
cargo test --workspace -- --include-ignored
cargo test -p warhorn_ui --test screens every_window_is_drawn -- --include-ignored   # one test
```

Tests that run in CI build their own small files in code.

Running and looking at the result:

```
cargo run --release -p warhorn -- play
cargo run -p warhorn -- --screenshot out.png --after 4 view scene village_1   # one picture, then exit
cargo run -p warhorn -- --hand "wait=2 key=I wait=1 shot=bag.png" play --load 1   # plays by script, then exits
cargo run -p warhorn_cli -- script coverage   # which script operations exist
cargo run -p warhorn_cli -- show code =menu_town   # scripts, menus, conversations, missions as code; without = every name that contains it
cargo run -p warhorn -- --console "wait 2; battle; agents; report faults; quit" battle random_scene_plain --a swadian_knight:9 --b nord_warrior:9
```

The last one uses the console of the game (the key left of 1, `help` lists the commands). Prefer it to temporary debug prints: it shows scripts, slots, parties, agents, props, sounds, screens and frame times, and `draw` shows colliders and paths. A new system gets its command in `crates/warhorn/src/console`.

Tests run without a window and cannot see rendering, shader or sound device errors, so also start the game after touching those. Global options such as `--display`, `--window-size` and `--volume 0` go before the subcommand.

## Architecture

Without Bevy: `warhorn_vfs` finds the game, `warhorn_formats` parses, `warhorn_data` loads a module (with `warhorn_terrain`), `warhorn_script` runs code, `warhorn_world` joins the last two into the campaign, and `warhorn_cli` inspects it all. With Bevy: `warhorn_render` → `warhorn_mission`, `warhorn_ui`, `warhorn_audio`, joined by `warhorn`, the client. Keep rules and state on the side without Bevy, where tests are fast and repeatable.

**Scripts and the world.** The logic of the game is in the compiled scripts of the module. `Machine<H>` (`warhorn_script`) runs them and knows only control flow, numbers, strings, positions and slots; everything else is an operation of its `Host`. The host is `warhorn_world::World`. Its `Host::find` asks one module after another (`troops`, `parties`, `realm`, `travel`, …) for an opcode, so a new operation goes into the `find` of the module it belongs to, wrapped in `done(…)` or, if it leaves something out or estimates it, `partial(…)`. Unknown operations are reported and skipped, never a crash. Edge cases of arithmetic and strings follow `docs/measurements`.

**State and determinism.** Randomness comes from the seeded generator of the machine. The hash of the state must be the same for the same seed and after saving and loading. A new field of `World` needs a decision in both `impl Hash for World` and `save.rs`; both name every field on purpose, so the compiler asks. What only exists for a moment (`ui`, `cues`) or belongs to the player (`options`) is in neither.

**From scripts to the screen.** Scripts never call the client. They leave requests in the world (`cues` for sounds, music, particles and weather; `realm.mission` for a scene; `ui` for screens), and the client collects them.

**Screens.** `warhorn_ui::Session` holds the machine and the open screen, and turns an `Action` into the next one. What is visible is built as a `Canvas` without a window, so tests press through screens by its `areas` and `words`; `plugin.rs` only draws it and reads the mouse. Coordinates are those of the original: x from 0 to 1, y from 0 to 0.75 upwards, stretched over any window. Places and sizes come from `game_variables.txt` of the module through `Markup`, and meshes from the module.

**Battles.** `warhorn_mission::battle` is the simulation: fighters, blows, minds, in fixed steps and without entities. `fight.rs` gives the fighters bodies and tells the scripts what happened; `mission.rs` applies the mission template. Damage is tested against `docs/measurements/blows-1.174.log`, so a change of its constants must keep that test.

**The game loop** is `crates/warhorn/src/play.rs`. There is one campaign, but two holders: `WindowUi.session.machine` while a screen or the map is open, and the `Campaign` resource while a scene runs. `lend` and `take_back` swap them, so take the campaign back before touching it from a menu. At the end of the file, `Bot` plays stories, line by line, through the real screens and scenes without a window; `WARHORN_STORY=<file>` gives `plays_the_first_days` another story. Buttons are found there by their words, so renaming one breaks stories.

**Coordinates.** Formats and scripts keep Warband's axes (z up). Only `warhorn_render` converts them to Bevy's (y up); use its functions, such as `to_bevy_vec`, instead of swapping axes elsewhere.

**Robustness.** Parsers return errors, never panic, and never allocate more than the input justifies. The game's own data has broken references (section 3.8 of the plan): show a placeholder, warn and go on.
