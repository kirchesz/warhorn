# The script language

How modules are built and what the compiled code means. For the format of an operation in the files see [PLAN.md, 3.5](../PLAN.md#35-script-machine); for when code runs see [triggers-and-callbacks.md](triggers-and-callbacks.md). [How to read the marks](README.md#how-sure-we-are).

## 1. From Python to the game

A modder writes lists of records in `module_*.py`. The compiler turns every name into its position in its list, counted from 0, and writes the `.txt` files. Names of variables, slots and constants are lost on the way, names of records are kept.

What follows for an engine:

- **Order is meaning.** Scripts compare ranges of numbers ("from this lord to that lord"), so records must never be reordered. Some records at the start of `troops`, `factions`, `items`, `strings`, `menus` and `party_templates` are used by the engine by number. Which ones exactly is **Unknown**; the guide only warns not to touch the first ones.
- `variables.txt` and `variable_uses.txt` are for the compiler, which keeps the numbers of variables stable between versions of a module. The original does not read them. Ours uses the names for reports.
- If a name occurs twice, the compiler takes the first record.

### Prefixes

| Prefix | Record | Prefix | Record |
|---|---|---|---|
| `anim_` | action | `psys_` | particle system |
| `fac_` | faction | `pfx_` | post effect |
| `icon_` | map icon | `prsnt_` | presentation |
| `ip_` | info page | `qst_` | quest |
| `itm_` | item | `scn_` | scene |
| `menu_` | menu, `mno_` its option | `script_` | script |
| `mesh_` | mesh | `skl_` | skill |
| `mst_` | mission template | `snd_` | sound |
| `p_` | party | `spr_` | scene prop |
| `pt_` | party template | `str_` | string |
| `tableau_`, `tab_` | tableau | `track_` | music track |
| `trp_` | troop | `dlga_` | line of a conversation |

## 2. Values

| Kind | How many | Lives | Starts as |
|---|---|---|---|
| Local variable | per block | while the block runs | not cleared, see below |
| Global variable | per module | in the saved game | 0 |
| Register `reg0`… | 66 are named (0–65) | everywhere, until overwritten | |
| String register `s0`… | 68 are named (0–67) | the same | |
| Position `pos0`… | 65 are named (0–64) | the same | |
| Slot | see section 3 | with its object | 0 |
| Script parameter | about 15 per call | the called script | |

- Values are whole numbers of 64 bits. The guide supposes that constants are limited to 2^53 because of the tag in the high byte. **Hypothesis.** What multiplication does was [measured](../PLAN.md#35-script-machine).
- A position holds three coordinates and a rotation. Positions from 64 on are used by siege towers for their own purposes.
- **Local variables are not cleared.** A script that is called many times in a row may see values of the last call, and on Linux and Mac values can be garbage. Modules are written with that in mind, so a machine that clears them is safe. A module that depends on stale values would be broken in the original too.
- A block with a condition and the block with its consequence do not share local variables, even in the same trigger.
- A script gives results back through registers, by convention from `reg0` on.
- Networking sends only 32 bits. That does not matter to us.

### Fixed point

Coordinates, square roots, angles and the like are whole numbers that stand for value × multiplier. The multiplier is a global setting that scripts change at any time and rarely change back. `position_get_rotation_around_z` does not follow it: it gives whole degrees with a multiplier of 1 and of 100 alike (**Verified**: a position turned by 270 degrees read 270, and riders whose turns were noted with 100 gave plain degrees). The same for x and y was not measured.

## 3. Slots

A slot is a numbered value that belongs to an object. Objects with slots: troop, party, party template, faction, item, scene, scene prop, prop in a scene, agent, team, quest, player (multiplayer).

- Every slot is 0 until it is set.
- Numbers go up to 2^20 − 1. The original allocates an array up to the highest number that is used, so memory grows with the number, not with the count.
- Slots of agents, teams and props in a scene end with the mission. The others are saved.
- Slots are the only sort of array that modules have. Many use the slots of an otherwise unused party or troop as a list.

## 4. Control flow

The language has no "if". A condition that fails ends its block:

- Outside of a `try` block, the whole trigger, script or option ends there, and it counts as **failed**.
- Inside, the machine goes to the next `else_try` of the same block, or behind its end.
- Code after a condition runs only if it holds, so several conditions in a row mean "and".

| Construct | Behavior |
|---|---|
| "or" | a condition marked with `this_or_next` is joined with the next one: at least one must hold. Chains are possible |
| "not" | `neg` turns the result of a condition around |
| `try_for_range` | from the lower limit up to, but not including, the upper one |
| `try_for_range_backwards` | from the upper limit minus 1 down to the lower one. Comments in the official files that say the limits have to be swapped are wrong |
| `try_for_agents`, `try_for_parties` | every agent, every party |
| `else_try` after a loop | allowed, belongs to the body of the loop |

- **Leaving a loop.** There is no "break". Scripts change the variable that holds the limit (the upper one, or the lower one of a backward loop), so the limit must be read again on every pass. **Verified** in Native. Loops over agents and parties are left by a condition at the start of the body that fails from then on. The same trick with a growing limit makes loops longer.
- **Scripts that can fail.** By convention their name starts with `cf_`. If one fails, the block that called it fails too. So a call works as a condition, but **not with "or"**: a call marked with `this_or_next` behaves like an ordinary call. As the last member of a chain it works.

## 5. Text

Text of a module may contain:

| Mark | Meaning |
|---|---|
| `{reg5}` | the number in the register |
| `{s5}` | the string in the string register |
| `{reg5?yes:no}` | the first text if the register is not 0, else the second |
| `{sir/madam}` | depends on the skin of the person: the first for skin 0, the second for skin 1. The guide says it works only in conversations |
| `{playername}` | the name of the player |
| `^` | new line |
| `{!}` | nothing is shown; it tells translators to leave the text alone |
| `_` in the files | space |

- A string that is written where it is used goes to `quick_strings.txt`, the others to `strings.txt`. For the engine they are the same.
- How a third gender or skin is treated by `{a/b}` is **Unknown**. The guide only collects complaints that modules with more skins have trouble with it.
- There is no operation that compares two strings in the original.
- An info page may have 16384 characters. The limit of other strings is **Unknown**.

## 6. Errors

The original reports a broken operation in red on the screen and in `rgl_log.txt` and goes on. The message has the number of the operation, a reason, the line of the block counted from 0, and where the block belongs. A large number, such as 1073741855, is an operation with the "or" bit; a negative one has the "not" bit.

Warhorn does the same in its own words; `report` in the console shows it.

## 7. Limits of the original

An engine that reads modules made for the original can rely on these. Ours does not enforce them unless something depends on it.

| What | Limit | Mark |
|---|---|---|
| Skills | 42, each 0 to 15 | **Verified** (four bits, 42 records in both modules) |
| Skins | 16 | Source; the low four bits of the troop flags, **Verified** |
| Factions | 128 | Source |
| Map icons for `party_set_icon` | 256 | Source |
| Items in the inventory of a troop, in the files | 64 | Source |
| Slots of an inventory in the game | 96 | Source |
| Stacks of a party | 6 in the files, 255 by scripts, 32 in the tooltip | Source |
| Entry points of a scene | 128 (0–127) | Source |
| Variation numbers of a prop | 127 | Source |
| Teams | about 8 in single player | Hypothesis, the guide only points to discussions |
| Choices of a repeating answer | 1024 | Source |
| Lights that reach the ground | 10 outdoors, 4 indoors | Source |
| Vertices of a mesh | 65535 | Source |
| Cultures in music | 6 | Source |
| Upgrades of a troop | 2 | **Verified** (fields of `troops.txt`) |
