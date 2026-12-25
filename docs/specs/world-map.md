# The world map

[How to read the marks](README.md#how-sure-we-are).

## 1. Parties

Name, flags and icon, menu (not used any more), template, faction, personality, behavior and its target, place, up to 6 stacks, direction.

- Party 0 is the player. Those of the file keep their numbers; others are made from templates and get new numbers. A script must ask whether a number is still valid.
- A template gives for each stack the least and the greatest number. How the level of the player changes it is not explained: **Unknown**.
- Locations are parties that never move.

### Flags

Matched with Native: **Verified** where "Checked with" names the users.

| Flag | Meaning | Checked with |
|---|---|---|
| low byte | icon | |
| `0x100` | disabled: not on the map, but scripts still find it | temporary parties |
| `0x200` ? | a ship: travels on water, rivers and bridges | |
| `0x400` | does not move | towns, castles, villages, lairs |
| `0x1000`, `0x2000` | middle, large name | castles; towns |
| `0x4000` | the player always sees it | all locations |
| `0x10000` | the engine does not decide for it | quest parties, lords |
| `0x20000` | disbands when it reaches a town | caravans |
| `0x40000` | belongs to a quest | quest parties |
| `0x80000` | no name, and it cannot be entered | bridges |
| `0x100000` | the number of members is limited by the leader | the player |
| `0x200000` | hides the number of defenders | villages, lairs |
| `0x400000` | shows its faction | towns and castles, armies |
| `0x1000000` ? | does not attack civilians | |
| `0x4000000` | civilian | farmers |
| bits 48 to 55 | goods it carries, times 50 kg. Slows it down | caravan: 20 |
| from bit 56 | gold it carries; no effect | |

### Behavior

Stand still, travel to a party, travel to a point, patrol around a point or a party, attack, avoid, escort, follow, be driven by another party (cattle), be in a town. "Track" is the same as "attack". For "negotiate" and "travel to a ship" the guide knows nothing.

- A party that has arrived where it traveled becomes invisible and stays; the engine does not tell the script.
- Which decision the engine takes when an enemy is near, and how it finds its way, cannot be changed by a module.

### Personality

**Verified** in the files: only a few values occur, and they fit this layout.

| Bits | Meaning | Range |
|---|---|---|
| 0–3 | courage: when to flee from a stronger party | 4 very timid, 8 neutral, 15 very brave |
| 4–7 | aggressiveness: 0 never attacks, 8 like an army | 0–15 |
| 8 | bandit: looks for prey by the gold and goods it carries | |

| Value | Who | Courage | Aggressiveness |
|---|---|---|---|
| `0x89` | armies | 9 | 8 |
| `0x07` | merchants, farmers | 7 | 0 |
| `0x0b` | escorted merchants | 11 | 0 |
| `0x138` | bandits | 8 | 3, bandit |

This was a hypothesis of the plan and can be taken as settled. The guide contradicts itself in one place, where the text gives merchants 8 and soldiers 11.

What the numbers mean in strength or distance is **Unknown**. Warhorn's thresholds are estimates (`crates/warhorn_world/src/travel.rs`).

### Meeting

Hostile parties meet when they come close. The size of the icon matters only with `auto_compute_party_radius` (Viking Conquest). The script `game_event_party_encounter` decides what happens; the menu in the record has no effect.

## 2. Speed

**Verified** in version 1.174, every part of it: 50 parties of the module for the formulas are at most 0.6% off, after one correction for all (0.9735, which we measured but cannot explain; the way that they made in an hour of the map is that much shorter).

> speed = 2.6 × pace × skill × morale × ground × night × script / (size × load)

| Part | Value | Our measurement |
|---|---|---|
| skill | 1 + 0.03 × path-finding of the party | the same |
| morale | 97.5% at 0 to 102.5% at 100, evenly. A party whose morale no script has set has 70 | the same with morale 0, 50, 70 and 99; `party_get_morale` gave 70 for all new parties, 3290 times |
| pace | four fifths of it the average, one fifth the slowest of all members, prisoners included | the same, with the pace of a member described below. 20 riders with 20 prisoners on foot keep 82% of their speed; if the pace of prisoners did not count, it would be 94% |
| size | the natural logarithm of 16 + members, where prisoners and spare horses are halves | the same. Half of an odd number of horses is rounded down |
| load | 1 + 0.7% for each kilogram that a carrier has to carry. Carriers are the members, each spare horse four times, and 3 more | the same with 100 to 500 kg |
| ground | forest 0.7 | the same |
| night | 0.6 | the same |
| script | `game_get_party_speed_multiplier` / 100 | the same with 50 and 150 |

- **Load** is the weight of *goods* in the bag of the hero who leads, plus 50 kg for each unit of goods in the flags. Weapons and armor in the bag do not count. Whether the bags of other heroes count was not measured: **Unknown**.
- **Spare horses** in the bags carry goods, but also count as half a member.
- **The pace of a member** comes from a skill: athletics for walkers, riding for riders. **Verified**, 0.2855 × (25 + skill), and for riders 5 levels more. Heroes get 1.25 levels on top.
  - A Swadian footman with athletics 3 has 8.0, a knight with riding 5 has 10.0. So the 20% and 25% that riders add are those of these two and not a rule.
  - Agility, the weight of the armor and the speed of the horse do not count, and neither does the skill of the other kind.
  - Whoever has the riding skill but no horse walks. A hero on foot rides as soon as there is a horse in his bag. That horse is not a spare one.
  - Riders are those with the flag "mounted", even if they fight on foot.
- How parties that are attached to another one count was not measured: **Unknown**.
- Ships have a fixed speed of 15 times the value of the script, by day and by night, however many are on board. **Verified.**

This answers an open question of the plan, why the lone player was 7% slower than knights: whoever rides with a low skill is slow. A hero with riding 1 has a pace of 9.2 instead of 10, which is 8%. Goods slow down further, 43 kg by 7%.

Warhorn follows this, without ships (`crates/warhorn_world/src/speed.rs`), and asks `game_get_party_speed_multiplier` where a module has it.

## 3. Sight

`seeing_range` (6.5), 10% further per level of spotting. In Diplomacy the script `game_check_party_sees_party` can decide. The original asked it 0 to 49 times per hour whether the player sees a party and 67 to 734 times whether others see each other, never whether somebody sees the player, and only up to a distance of about 7 by day and 3.2 by night (**Verified** in a few hours of one campaign). How size, forests and night change it is **Unknown** in the guide. Warhorn asks the script for the player and before a party reacts to another; a party that is not seen is not reacted to.

Tracks: `track_spotting_multiplier` (0.8) times the skill; 0 switches them off.

## 4. Factions

Name, flags, coherence (relation among its members), relations, ranks (not used), color.

- Relations go from −1 to 1 and are the same in both directions. 0 is neutral, everything below is hostile, and parties attack more eagerly the lower it is.
- One flag hides the name in the tooltip (innocents, merchants).
- The *culture* of a place is not a faction but a set of troops, by script. In music there can be six.
- `fac_player_faction` holds the relations of the player; `fac_player_supporters_faction` is the player's own kingdom; the global `$players_kingdom` says whom the player serves.

## 5. Icons

Flags, mesh, scale, sound while moving, and the place of the flag.

- Flag `0x1` turns off the shadow. **Verified** by its users, 30 towns and the like.
- An icon that walks is a vertex animation: the first frame is not used, the second is the standing pose, the rest is the walk.
- Beside everyone who travels, the player too, stands the number of the party, with prisoners as "62+2", in the color of the faction and without a dark edge; only places have names. **Verified** in three pictures at 1280x960: it begins right of the middle of the icon, at about 0.05 units of the map, the middle of its digits is about 0.16 above the ground, and they are 0.12 high, which is 0.30 to 0.33 of a rider. It grows and shrinks with the riders.
- The box about a party has the same number behind its name, "King Graveth's Party (208 + 3)". **Verified**.
- Riders and their flags throw shadows on the ground. **Verified** in a picture of the night.
- Whoever rests stands, also while the game is paused; whoever travels stays in the middle of a step then. **Verified** in the same pictures.
- The camera comes as near as about 6.2 units. It is taken from where the horizon is in two pictures.
- Icons have one mesh only in the original.
- Event −70 lets a script add to the icon, for example the banner of a lord. Warhorn runs it when it puts an icon up.

## 6. The ground

| No. | Terrain | No. | Terrain |
|---|---|---|---|
| 0 | ocean | 9 | mountain forest |
| 1 | mountain | 10 | steppe forest |
| 2 | steppe | 11 | forest |
| 3 | plain | 12 | snow forest |
| 4 | snow | 13 | desert forest |
| 5 | desert | 21 | shore |
| 7 | bridge | 22 | foam |
| 8 | river | 23 | waves |

- Trees are drawn from the meshes `map_tree_`, `snow_tree_`, `steppe_tree_` and `desert_tree_` + a letter from `a` on. `module.ini` says how many there are of each. Which one stands where seems to be drawn; Warhorn draws one for each triangle of forest.
- Which tree stands on which ground, and the material of trees and terrain, is fixed in the engine.
- Nobody can walk on ocean or mountain. Parties that a script puts there are an error in the module.

## 7. Time

An hour of the map lasts 1 / `time_multiplier` seconds, 4 in Native. Ctrl and Space make it ten times as fast (**Source**, from an example of the guide). Whether they are held or pressed once is **Unknown**. The date comes from a script.
