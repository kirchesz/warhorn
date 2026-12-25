# How the original engine behaves: a specification

This folder describes what Warband does with a module: the language of the scripts, when the engine calls them, the rules of fighting, the map, the screens, the resources. It is written for people who work on Warhorn, and it says for each topic what we know, how sure we are, and whether Warhorn does the same.

[PLAN.md](../PLAN.md) stays the source of truth for file formats, measurements and stages. If the two disagree, the plan wins until a measurement decides.

| File | What is in it |
|---|---|
| [scripting.md](scripting.md) | files of a module, names and numbers, variables, slots, strings, control flow, limits |
| [triggers-and-callbacks.md](triggers-and-callbacks.md) | timed triggers, events with their numbers and parameters, scripts that the engine calls by name |
| [items.md](items.md) | item kinds, statistics, properties, capabilities, modifiers, carrying, books and food |
| [troops.md](troops.md) | troops, attributes, skills, proficiencies, experience, choice of equipment, faces and skins |
| [combat.md](combat.md) | damage, armor, speeds of weapons, missiles and people, hit detection, kicks |
| [animations.md](animations.md) | flags, priorities and which action belongs to which weapon |
| [scenes-and-missions.md](scenes-and-missions.md) | mission templates, spawn records, scenes, props, lights, level of detail |
| [world-map.md](world-map.md) | parties, templates, factions, behavior, speed, map icons, terrain types |
| [interface-and-effects.md](interface-and-effects.md) | conversations, menus, quests, presentations, music, sounds, particles, tableaus |
| [module-ini.md](module-ini.md) | every known key, its values in our two modules, and whether Warhorn reads it |
| [resources.md](resources.md) | BRF, multi-part meshes, vertex animation, load order, error messages, translations, the scene editor |
| [differences.md](differences.md) | **start here to work on the engine:** what was confirmed, where Warhorn differs, what to do first |

## Where this comes from

1. **The guide:** a public compilation of what modders found out in fifteen years, read on 2026-12-23. It has no license and no terms of use, so nothing is copied from it. This specification contains facts, names and numbers, put in our own words and in our own order.
2. **The files of the game,** version 1.174, modules `Native` and `Diplomacy 4.litdum`. Numbers of flags and events were matched with the records that use them.
3. **Our own measurements** in [docs/measurements](../measurements).

**If you write code of the engine, this folder is all you need, and you must not read the guide:** some of its pages print decompiled code of the original. Read [clean-room.md](../clean-room.md) first. It says what each side may read, and it is the reason why there are no links to the guide here.

The rules that others had taken from such code are described here only as far as we saw them ourselves in version 1.174. The modules for that are made by `warhorn_cli script reference <folder>`, with `--formulas` for computer players, `--player` for the player and the speed of blows, and `--levels` for the distances of simpler meshes. The logs are `formulas-1.174.log`, `formulas-more-1.174.log` (experiments added later), `formulas-changed-1.174.log` (another `module.ini`), `player-1.174.log` and `speed-1.174.log` (five powers of the speed). `warhorn_cli script compare <log>` prints every number of the original next to the law.
## How sure we are

The words are those of the plan:

- **Verified**: counted in the files, or measured in the original by us.
- **Source**: stated by the guide, not checked by us. None of these statements is known to come from decompiled code.
- **Hypothesis**: plausible, needs checking.
- **Unknown**: nobody knows, or the guide has only a placeholder.

A statement without a mark is **Source**. The guide itself calls many chapters unfinished; where it has nothing, this specification says so instead of guessing.

## Words

| Word | Meaning |
|---|---|
| Module System | the Python files that modders edit and compile to the `.txt` files that the game reads. We only have the `.txt` files |
| troop, agent | a record of `troops.txt`, and somebody in a scene who was made from it |
| party, party template | somebody or something on the map, and the recipe for creating one |
| mission, scene | the rules of what happens (mission template), and the place where it happens |
| hero | a troop that exists once and has its own name, inventory and health |
| imod, imodbit | the number of an item modifier, and the bit that allows it for an item |
| fixed point | a whole number that stands for a fraction: value × multiplier |
