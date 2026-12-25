# Warhorn

An unofficial engine for Mount & Blade: Warband, written in Rust with Bevy.

Warhorn is not affiliated with TaleWorlds Entertainment. It contains no game files and **requires your own copy of Warband**, which it only reads and never changes.

Status: early development, first playable version. `warhorn play` starts a new game of Native: create a character, travel the map, trade, recruit, walk around in towns, talk, take quests, fight, collect loot, save and load. Sounds, music, weather and particles are in. Faces cannot be edited, and many numbers are still estimates. The other commands show single models, scenes, troops, battles and menus, and the tools read and check the game's data. See the [plan](docs/PLAN.md), the [specification of the original](docs/specs/README.md) and the [gallery](docs/gallery/README.md).

![A village shown by Warhorn](docs/gallery/village-day.jpg)

More pictures are in the [gallery](docs/gallery/README.md).

## Download and play

Take the archive for Windows from the [releases](../../releases), unpack it anywhere except into the folder of the game, and open `warhorn.exe`. It finds the Steam copy of Warband by itself. [docs/PLAYING.md](docs/PLAYING.md) has the rest: other folders, languages and modules, keys, and where saved games are.

## Build

You need Rust 1.97.1 or newer and, on Windows, the MSVC build tools. Only Windows is tested.

```
cargo build
```

## Run

```
cargo run -p warhorn_cli -- doctor             # find the game and describe it
cargo run -p warhorn_cli -- check resources    # read every BRF, SCO and DDS file
cargo run -p warhorn_cli -- brf show helmets   # list a BRF file
cargo run -p warhorn_cli -- brf show skel_human  # show a record by name
cargo run -p warhorn_cli -- check module Native  # read module data, report broken references
cargo run --release -p warhorn -- play         # play Native; also --load 1, --language ru, --saves <folder>
cargo run -p warhorn_cli -- show troop swadian_knight
cargo run -p warhorn_cli -- show code =menu_town  # scripts, menus, conversations and missions as code
cargo run -p warhorn_cli -- terrain village_1  # generate terrain and describe it
cargo run -p warhorn_cli -- check terrain Native  # compare heights with the original
cargo run -p warhorn_cli -- script run Native game_start --seed 1  # also --hours 72
cargo run -p warhorn_cli -- script coverage    # which script operations are implemented
cargo run -p warhorn_cli -- sim --days 100 --seed 1  # let the campaign run without a window
cargo run -p warhorn -- map                    # travel; also --at town_1, --go town_6, --language ru
cargo run -p warhorn -- view mesh warhorse     # L: level of detail, B: collision body
cargo run -p warhorn -- view scene village_1   # G: entry points; also --night, --sunset
cargo run -p warhorn -- view troop swadian_knight --action ride_4  # arrows: actions, N: equipment
cargo run -p warhorn -- view particle torch_fire  # arrows: other particle systems
cargo run -p warhorn -- walk town_1_center     # also --mounted, --night, --troop <id>, --entry <n>
cargo run -p warhorn -- battle quick_battle_scene_1 --a swadian_knight:10 --b nord_warrior:20  # also --watch, --night, --rain 60, --snow 60, --lords (armies of kingdoms, with the tactics of the module)
cargo run -p warhorn -- battle castle_1_exterior --a swadian_militia:30 --b nord_warrior:60  # a siege: A holds the walls
cargo run --release -p warhorn -- battle quick_battle_scene_1 --a swadian_infantry:1000 --b nord_warrior:1000 --size 2000 --watch  # a thousand on each side; without --size, 200 people fight at a time
cargo run -p warhorn -- ui menu start_game_0   # character creation
cargo run -p warhorn -- ui dialog ramun_the_slave_trader
cargo run -p warhorn -- ui presentation banner_selection
cargo run -p warhorn -- ui menu start_game_0 --module "Diplomacy 4.litdum" --language ru
```

In `play`, the mouse chooses in menus and on the map. On the map P opens the party, I the inventory, C the character and N or Q the notes. In a scene F talks to people and opens doors, I opens the inventory where the mission allows it, and Tab leaves. Escape opens the menu with the options, saving and loading: there are eight places, and the game also saves itself once a day. The start menu offers the tutorial where the module has one. Saves are kept in `%APPDATA%\Warhorn\Saves` and the options in `%APPDATA%\Warhorn\settings.txt`, or both in the folder given with `--saves`. Options that are drawn faintly have no effect yet, and keys can be read there but not changed. In the windows of items, drag things with the mouse, or press one and then the place where it should go; with Ctrl it goes to the other side at once. What lies under "Discard" is lost when the window closes. In the party window, press a soldier to see what can be done with them.

On the map, click a place or a party to go there, and your own party to stop. Time passes while you travel or hold Space, and ten times as fast while you hold Ctrl and Space. WASD moves the view, the right mouse button turns it and the wheel zooms, as far out as `map_max_distance` of the module says. A click of the right button on a party opens the menu of the module.

In the interface, click a choice or press 1 to 9; Escape closes the window.

When walking, use WASD and the mouse, Space to jump and Caps Lock to walk slowly. F opens doors, turns winches, picks up what you look at (within 2.5 m, and with a free slot) and gets on and off a horse, also in battles, where riders get off and on horses that nobody rides; G drops the weapon in your hand, and then your shield (javelins cannot be dropped), X turns a javelin or throwing axe into its form for fighting and back, E kicks; R switches between the eyes and the shoulder, Escape frees the mouse. On a horse, W and S change the speed, and A and D turn.

In a battle, the left mouse button strikes or shoots and the right one guards: move the mouse right before or after the click to choose the side. The wheel changes weapons. Plus and minus move the camera behind the shoulder farther and nearer, where `can_adjust_camera_distance` of the module allows it. The number keys choose who gets orders (0 is everyone) and open the list of orders, and so does Backspace; then F1 to F3 choose a kind of order and F1 to F7 the order itself. Where the module answers Backspace with a map of the battle, as Native and Diplomacy do, the map is used with the mouse; Backspace puts it away. With `--watch` the camera follows the battle until you take it with WASD or the right mouse button.

In the viewer, move with WASD, Q and E, hold the right mouse button to look around, use the wheel to change speed and Shift to go faster.

### The console

The key left of 1 opens a console in every mode of the game; the same key or Escape closes it. Time goes on meanwhile, but the game does not hear what is typed. `help` lists the commands by the part of the game, `help scene` those of one part, and those with a star change something. While you type, a list under the line offers what fits there: commands, and what each of them takes, such as ids of the module, parties and fighters that exist now, `$` globals, options or choices of the open screen. Parts of ids and names are found, too: `goto praven` offers `p_town_6`. Tab takes the marked one, the arrows mark another, which Enter takes, too, and Escape hides the list. Tab without a list asks for it, also on an empty line. Without a list, or above its first line, the arrows bring back old lines; PageUp, PageDown and the wheel scroll. Everything is also printed to the terminal, and `log <file>` writes it into a file.

| Group | What it can tell, with examples |
|---|---|
| `engine` | frame times (`perf`; `fps` shows the frames per second in the corner until it is called again; `costs on` and then `costs` show what takes the time of a frame), `detail` (how simply far figures are drawn; `detail 2` shows the best meshes twice as far away), `surface plain` (materials without relief and gloss; `surface full` brings both back), entities, `assets images`, cameras; `pause`, `step 0.5`, `speed 0.2`; options (`set shadows 0`) |
| `data` | `module`, `find looter`, `show itm_long_axe`, `code =menu_town`, `resource town_house_a`, `missing`, `ini map` (keys of `module.ini`, their values and whether they are read) |
| `scripts` | `report faults`, `profile on` and `profile`, `watch <script>` and `calls`; `call <script> 1 2`, `op str_store_troop_name s5 trp_player`; `global`, `reg`, `str`, `pos`, `slot party town_6`, `hash` |
| `campaign` | `campaign`, `parties looters`, `party town_6`, `troop trp_knight_1_1`, `kit trp_swadian_knight`, `triggers`, `factions kingdom_1`, `quests`, `messages`, `saves check`, `zoom 8 90` (how far the camera of the map is, and how it is turned), `rush 20` (how much faster time passes with Ctrl and Space); `gold 500`, `give itm_sword_medieval_a 1 13` (count and modifier), `join trp_swadian_knight 3`, `goto town_8`, `hours 24`, `context town_6` (the menu of a party on the map), `statistics` (what the player has done) |
| `scene` | `scene`, `battle` (the sides, and what the scripts say about hits), `riders` (how cavalry spends its time), `tactics` (where groups stand and what scripts told them), `archers` (whom missiles hit, and what keeps archers from shooting), `agents`, `agent 5`, `gauge 5` (how hard and fast someone strikes, shoots and runs, and why, what their blows crush through, how far a rider can turn to shoot, and what hangs on their body), `props door`, `strike 12 50` (damage to a prop), `ahead`, `particles`; `place` (shows the name of the scene and the position in the corner until it is called again); `still`, `heal`, `kill enemies`, `teleport entry 1`, `face 10 20 3`, `mount 5 8` and `dismount 5` (who and which horse), `things` (what lies in the scene), `drop 5`, `pickup 5 12`, `kick 5` and `mode 5` (the other form of the weapon), `director` (the camera that scripts hold; `director off` gives it back), `overlays` (what scripts show over the scene, what is under the mouse and who has it; `click 15` presses one), `outdoors` (the textures of the ground and the sky, their size and format, and what was replaced) |
| `sound` | `sounds`, `music`; `play snd_click`, `track fight`, `silence` |
| `screens` | `screen`, `areas`; `press 0`, `menu menu_camp`, `dialog trp_ramun_the_slave_trader`, `presentation <id>`; `keys` (what scripts see as held and which keys they ask about) |

`draw` shows what cannot be seen: `solids` (collision bodies), `paths` (faces to walk on), `minds` (whom people are after and which way they take), `agents`, `props`, `sources` (lights, particles, sounds, entry points), `areas` (what can be pressed), `place` and `fps`. The same word again hides it, and `draw off` hides all.

`--console "<commands>"` runs commands by itself, separated by semicolons. `wait <seconds>`, `shot <file.png>` and `exec <file>` help there, and with `quit` nobody needs to play:

```
warhorn --console "profile on; wait 5; profile; battle; quit" battle random_scene_plain --a swadian_knight:20 --b nord_warrior:30
```

### Options of every command

`--volume <percent>` sets how loud the game is, and 0 turns the sound off. `--display <number>` opens the window on another display, and `--window-size 1280x960` sets its size, whatever the options say. `--hand "<steps>"` moves the mouse and presses keys by a script, such as `"at=0.5,0.5 click key=I shot=bag.png"`; `rclick` is a click of the right button; `type=goto+praven` writes letters, with `+` for a space. `hold=W wait=1 free=W` holds a key, `rdown` and `rup` the right button, and `#207` is the key with that number in scripts (here End).

Warhorn looks for the game in this order: `--game-dir <path>`, the `WARBAND_DIR` environment variable, then your Steam libraries.

## Test

```
cargo test
```

These tests use small files generated by code. To also run the tests that need the game, set `WARBAND_DIR` and add `-- --include-ignored`.

## Compare with the original

Some details of the script machine can only be learned from the original game. This makes a test module from your own copy of Native, in a folder you choose, and prints what to do with it:

```
cargo run -p warhorn_cli -- script reference <folder>
```

With `--blows` the module measures how much blows and arrows hurt, and with `--classes` it asks who is infantry, an archer or cavalry. With `--formulas` it measures the rules of [docs/specs](docs/specs/README.md): speed of weapons, missiles, people and parties, damage, shields, equipment, experience. Then there are two modules, the second one with other settings, and both run by themselves for about a quarter of an hour after a new game was started. With `--player` it measures the same rules for the player, who needs somebody at the keys, and how damage grows with the speed of a blow; with `--levels` it shows at what distance the original changes to simpler meshes, to be read from pictures. With `--riders` it measures blows from galloping horses, couched lances, at which moment a strike is how fast, and weather, again with two modules that run by themselves; with `--outfits` what soldiers take into battle from what they own, in four minutes. With `--events` it writes down which events come when and what their answers do, how far riders turn and how often scripts are asked, and with `--looks` it shows where people carry things and the bar of a prop, asks for clicks, and measures what crushes through a block. With `--rest` it measures what these left open: how far riders turn with blows, blocks and lances, what crushes from a horse and at a run, and what scripts are told about hits. What the lines of a log mean is written in [docs/measurements](docs/measurements/README.md). `script compare <log>` prints the numbers of the original next to the rules.

## Layout

| Crate | Job |
|---|---|
| `warhorn_vfs` | finds the game and gives read-only access to it |
| `warhorn_formats` | parses BRF, SCO, DDS, WAV and module text files |
| `warhorn_data` | loads a module's resources and data |
| `warhorn_terrain` | generates outdoor terrain and plants from a terrain code |
| `warhorn_script` | runs module scripts: control flow, numbers, strings, slots, triggers |
| `warhorn_world` | the campaign that scripts act on: troops, parties, factions, quests, time, travel, battles between parties, menus, conversations, presentations |
| `warhorn_render` | turns them into Bevy meshes and materials |
| `warhorn_mission` | puts a scene together: terrain, sky, objects, lights, characters, collisions, movement, battles |
| `warhorn_audio` | plays sounds, voices and the music that suits the situation |
| `warhorn_ui` | draws menus, conversations, presentations and the words on the map in the font of the game |
| `warhorn_cli` | checks and inspects game data |
| `warhorn` | the client |

## Release

`tools/package.ps1` builds the programs and packs them, with the licenses of everything they are built from, into `dist`. For a release, set the version in `Cargo.toml`, describe it in `CHANGELOG.md` and push a tag such as `v0.1.0`: GitHub then tests, packs and makes a draft, which a person publishes.

## Contribute

- Read [docs/PLAN.md](docs/PLAN.md) first; section 1 has the rules. Never add files, text or shaders of the game, or code without a license.
- **Read [docs/clean-room.md](docs/clean-room.md) before you work on damage, armor, blocks, speeds, missiles, equipment, faces, proficiencies, the speed of parties or level of detail.** Whoever has read decompiled code of Warband on one of these topics cannot write the engine for it, but can measure and describe.
- What is not in the files and was not measured is an estimate. Say so in a comment and in the plan.

## License

The code and the documents are under the [MIT license](LICENSE). The pictures in `docs/gallery` show models, textures and scenes of Mount & Blade: Warband, which belong to TaleWorlds Entertainment, and are not covered by it. Mount & Blade is a trademark of its owner; the name is used here only to say what the engine is for.
