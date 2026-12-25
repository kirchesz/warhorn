# Missions, scenes and props

[How to read the marks](README.md#how-sure-we-are). The order in which triggers run is in [triggers-and-callbacks.md](triggers-and-callbacks.md), fighting in [combat.md](combat.md).

## 1. Mission templates

Flags, type, description, spawn records, triggers. The type (−1 or 8 in our modules) is ignored by the engine.

| Flag | Meaning | Checked with |
|---|---|---|
| `0x1` | arena or teams: enemies are told by their team | arena, training, duels. **Verified** |
| `0x2` | battle: the player cannot open the inventory | battles. **Verified** by the users |
| `0x10` | commits casualties | duels with lords. What it does is **Unknown** |
| `0x100` ? | no blood | no user |
| `0x10000` | the inventory of the player is saved before and restored after the mission | battles of the campaign |

### Spawn records

| Field | Meaning |
|---|---|
| entry point | 0 to 127 |
| spawn flags | who may appear here |
| alter flags | what they do not wear |
| behavior | group and whether they start alarmed |
| number | how many appear at the start |
| items | up to 8, worn instead of what was taken away |

**Who** appears:

- *Scene source:* heroes whose record names this scene and entry point. They appear at the start.
- *Visitor source:* people that scripts have set with `set_visitor` and the like, also later.
- *Defenders, attackers:* the sides of the battle. The attacker is who began it.
- Only the leader, no leader, only soldiers, no companions; infantry, archers or cavalry first; in reverse order.
- A team from 0 to 5.
- *No auto reset:* without it, an entry point that a script has moved goes back to its place after a few frames.

**Left off:** each weapon slot, all weapons, head, only closed helmets, body, feet, hands, horse. "Everything" includes the feet; "all" and "all but the horse" do not. One flag allows heroes only civilian clothes.

## 2. Battle size

The original limits the number of agents and calls the rest as reinforcements. `battle_size_min` and `battle_size_max` limit the slider. The guide points to discussions about how the sides share the places, without the result: **Unknown**. Warhorn has its own rule and allows more.

## 3. Weather

Only fragments: rain and snow cannot fall at the same time; a global value for clouds also sets the fog; rain slows bows and crossbows ([combat.md](combat.md#5-missiles)); crossbows are said to be worse in fog. Scripts set the weather when the mission begins (events −19 and −20).

## 4. Scenes

Name, flags, mesh and body of rooms, least and greatest position, water level, terrain code, passages (not used any more), troops whose inventories are the chests, and the outer terrain.

| Flag | Meaning | Mark |
|---|---|---|
| `0x1` | indoors: no sky, no sun | **Verified** (204) |
| `0x2` ? | shows the sky all the same | Source, no user in Native |
| `0x100` | the ground comes from the generator | **Verified** (338) |
| `0x200` | another ground every time | **Verified** (random scenes) |
| `0x400` | places entry points by itself | **Verified** (random scenes) |
| `0x800` ? | says "no horses"; only scripts ask for it | Source, no user in Native |
| `0x1000` | muddy water | one user. **Hypothesis** |

- A chest is a prop of the kind "container"; its variation number is its place in the list of troops.
- The player cannot leave the rectangle between the least and the greatest position. Where the border lies for scenes from the generator is an unwritten chapter of the guide.
- Character creation is no scene of the module: the engine shows the mesh `ch_meet_plain_a` under the first sky of the list, and the person in the action `stand_man`.

### Terrain code

The guide only lists the fields of a generator tool: river, shade, deep water, no grass, size of the cells, kind of terrain, three seeds (flora, river, terrain), vegetation, ruggedness, valley, height of the hills, size in both directions. [PLAN.md, 3.3](../PLAN.md#33-terrain-code-and-generator) knows more.

## 5. Objects in a scene

| Kind | Object | Kind | Object |
|---|---|---|---|
| 0 | prop from the scene file | 6 | item dropped by somebody |
| 1 | entry point | 7 | item left by a missile |
| 2 | item from the scene file | 8 | item left by a dead body |
| 3 | **Unknown** | 9 | **Unknown** |
| 4 | tree, stone | 10 | prop made by a script |
| 5 | passage | | |

Kinds 0, 1, 2, 4 and 5 are **Verified** in the scene files. Each object has two variation numbers up to 127; their meaning depends on the kind. For props, scripts read them.

## 6. Props

Low byte of the flags, **Verified** in part ([PLAN.md, 3.4](../PLAN.md#34-module-text-files)): 5 container, 8 limit for computer players, 9 barrier, 10 edge of the scene, 11 ladder, 12 barrier of any shape, 13 dropped item. A limit for the player and one of any shape for computer players exist by name.

| Flag | Meaning | Checked with |
|---|---|---|
| `0x800` | shows a bar with its hit points | catapult, doors |
| `0x1000` | always stands at entry point 0 | the inventory of the player |
| `0x2000` | dynamic | "Shield". Effect **Unknown** |
| `0x4000` | invisible | lights, barriers |
| `0x8000` | can be destroyed | catapult, doors, dummy |
| `0x10000` | can be moved by scripts, together with its body; casts no shadow in the original | doors, flags, siege equipment |
| `0x20000` | turns to the player | flags |
| `0x40000` | falls and rolls | one box |
| `0x100000` | missiles do not stick | gourd |
| from `0x10000000` | seconds that using it takes | ladders, winch, doors |

Hit points are a field of their own.

### Destroying

A prop with the flag `0x8000` loses hit points by blows and missiles; event −42 for each hit, −43 when none are left. **Verified**, with blows at props:

- **A prop with 0 hit points in the file has 100.** So have the dummies that stand in scenes of Native. The gourd has its own 1. Scripts give catapults 1600, trebuchets 2400 and the door of a cart 300. Props that a script puts into the scene had 100 whatever the file said.
- **−42** is told the prop and the damage. `pos1` is the place of the hit, x of `pos2` the number of who struck, times the fixed point multiplier. The hit points are still those of before.
- **The answer of −42 replaces the damage**: with 10 every blow took 10.
- **−43** is told the prop and who struck, and the hit points are already 0 or less.
- Props without the flag get −42 as well, with a damage of 0, and lose nothing.
- Weapons with a bonus against shields did 49 where others did 45, 1.1 times as much. The guide says this of buildings and catapults.
- How much a blow does depends much on the moment at which the weapon reaches the prop, from 1 to 132 with the same weapon.

**The bar** of a prop with the flag `0x800` was seen while the player stood before it and looked at it, also before the first blow. It lies a little below the middle of the picture and takes 0.4 of its width, red, and black where hit points are lost. Below it stands the text `ui_destructible_target` of the language files, "Destructible target" in English, on a dark plate. It is the same for every prop, since props have no name. A hit makes the bar shorter at once. **It is seen up to 3.5 m** from the prop to the player and not from 4 m on; between them nothing was tried. **A prop without triggers of its own shows no bar**, at no distance and also with the flag; the one that showed it had both −42 and −43.

Warhorn does the same, also with props that scripts put into a scene. It shows the bar up to 3.75 m, an estimate between the two distances, with the same text below it.

### Numbers of a variation

`prop_instance_get_variation_id` gives the first of the two numbers of an object in the scene, `prop_instance_get_variation_id_2` the second. **Verified** in a scene with known numbers. Warhorn does the same.

### Using

- A prop can be used if it has a time for it (0 is allowed: at once), the event −44, and a body. The words next to it come from `game_get_use_string`.
- The player holds the key (F) until a bar is full. Events: −47 at the beginning, −48 when broken off, −44 when done. Then it starts again, unless the script locks the prop for a while.
- It is broken off when somebody touches the body of the prop. A prop whose body a script has switched off cannot be used.
- In single player all this works only with `can_use_scene_props_in_single_player = 1`. It is 0 in Native and Diplomacy, so there the player opens castle doors by force, or scripts do it.

### Lights

At most 10 lights outdoors and 4 indoors reach the ground; the others light people and props only. Warhorn has no such limit.

## 7. Level of detail

**Verified** on 2026-12-23 with `script reference <folder> --levels`: soldiers at growing distances hold a box that has another color at each level. The full mesh is shown up to the distance

> D = 10 m × √( (width + height) / 2300 × (0.75 + 0.5 × detail) × 75° / view )

then `lod1` up to 2 D, `lod2` up to 4 D, `lod3` up to 8 D, and `lod4` beyond. The window is in pixels, *detail* is the option for the detail of characters (`character_detail` in `rgl_config.txt`, from 0 to 1), and *view* is the field of view **from top to bottom**, the number that `mission_cam_set_aperture` takes.

In a window of 1920 × 1080 with a field of view of 75°:

| | lod1 from | lod2 | lod3 | lod4 |
|---|---|---|---|---|
| detail 0 | 9.9 m | 20 m | 40 m | 79 m |
| detail 1 | 12.8 m | 26 m | 51 m | 102 m |

What was seen, with the last soldier before the change and the first one after it:

| Window, detail, view | lod1 | rule | lod2 | rule | lod3 | rule | lod4 | rule |
|---|---|---|---|---|---|---|---|---|
| 1024 × 768, 0, 75° | 7.6–8.1 m | 7.6 | 14.4–15.4 | 15.3 | 29.0–30.8 | 30.6 | 59.3–63.2 | 61.1 |
| 1024 × 768, 0, 40° | | | | | 39.2–41.5 | 41.9 | 81.8–87.3 | 83.7 |
| 1024 × 768, 0.5, 75° | 8.6–9.2 | 8.8 | 16.6–17.7 | 17.7 | | | | |
| 1024 × 768, 0.5, 40° | 11.9–12.7 | 12.1 | 23.2–24.8 | 24.2 | | | | |
| 1280 × 960, 1, 75° | 10.6–11.3 | 11.0 | 21.7–23.2 | 22.1 | 41.5–44.1 | 44.1 | 87.3–93.2 | 88.3 |

The distance is that between the camera and the hand, up to half a meter. A mesh of 16 cm and one of 1.2 m change at the same place, so size does not count.

Warhorn follows this formula with the view of its own camera, and has "Character Detail" in its video options (`crates/warhorn_render/src/detail.rs`).

Meshes may lack any level; the next one that exists is used. **Hypothesis.**
