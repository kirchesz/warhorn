# Items

[How to read the marks](README.md#how-sure-we-are). What weapons and armor do in a fight is in [combat.md](combat.md), which animation belongs to which capability in [animations.md](animations.md).

## 1. A record

Name, plural, meshes, properties, capabilities, value, allowed modifiers, statistics, factions that sell it, triggers.

Kinds are the low byte of the properties. **Verified** for 1 to 15, see [PLAN.md, 3.4](../PLAN.md#34-module-text-files). After them come pistol, musket, bullets, animal and book. An animal is a horse that nobody can mount. The kind decides how someone stands and walks, the capabilities decide how they strike.

### Meshes

The first mesh is the ordinary one. Others are chosen by a purpose or by a modifier:

| Purpose | When it is shown |
|---|---|
| inventory | in windows, on the display of ammunition, and lying on the ground |
| flying | the missile in the air |
| carried | sheathed: scabbard, quiver, bow case. Not possible for crossbows |
| modifier bits | instead of the ordinary mesh if the item has that modifier. Can be combined with a purpose |

Scabbards and quivers are vertex animations: a scabbard with and without its weapon, a quiver with fewer and fewer arrows. See [resources.md](resources.md#3-vertex-animation).

## 2. Statistics

Values are limited to 255, except the length and speed of missiles and the size of horses (1023) and hit points (65535). Damage has two more bits for its type: 0 cut, 1 pierce, 2 blunt. **Verified** in the files.

| Kind | Needed skill | Meaning of the statistics |
|---|---|---|
| one-handed, two-handed, polearm | strength | speed, length in cm, damage of swing and thrust |
| bow | power draw | speed of drawing, speed of the missile, damage, accuracy |
| crossbow | strength | speed of reloading, speed of the missile, damage, accuracy, shots before reloading |
| thrown | power throw | speed, speed of the missile, damage, length, number in a stack |
| pistol, musket | must be 0 | as crossbow |
| arrows, bolts, bullets | | damage added to that of the weapon, number, length (how deep the missile sticks) |
| shield | shield skill | hit points, resistance (body armor), speed, **half** width (length), height (missile speed; only for shields that are not round) |
| head, body, foot, hand armor | strength | protection of head, body and legs |
| horse, animal | riding | armor, hit points, speed, maneuver, charge, size in percent |
| goods | | quality of food, number of portions |

- Weight is in kilograms, up to 63.75 with the Native compiler, and is shown with one decimal.
- *Abundance* is the relative frequency at merchants and in loot. 100 is normal. The exact rule is **Unknown**.
- Missiles above about 200 m/s can pass through people in the original.
- The protection of all pieces adds up for each part of the body. **Hypothesis**, and what Warhorn does.

## 3. Properties

Values were matched with the items that have them (Native): **Verified** where the users of the bit leave no doubt, otherwise the name is **Source**. The same bit can mean different things for different kinds.

| Bit | Name | Effect | Checked with |
|---|---|---|---|
| `0x100`–`0x800` | attach | where the mesh sits; all four bits: a mesh with bone weights | boots, armor |
| `0x1000` | unique | never in loot | |
| `0x2000` | always loot | always in loot | |
| `0x4000` | no parry | says "cannot block". Blocking itself depends on the capabilities | dagger, sickle, knives |
| `0x8000` | default ammunition | used if a troop has none of its own | arrows, bolts |
| `0x10000` | merchandise | sold in shops | 385 items |
| `0x20000`, `0x40000` | wooden attack, wooden parry | other sounds | clubs, staffs; shields |
| `0x80000` | food | | fish, cheese, honey |
| `0x100000` | no reloading on horseback | | heavy crossbows |
| `0x200000` | two hands | no shield with it | two-handed axes, bows |
| `0x400000` | primary | troops use it as a weapon only with this | |
| `0x800000` | secondary | no effect known | |
| `0x1000000` | body armor: covers legs; head: hair stays visible; ammunition: may pierce shields | | armors |
| `0x2000000` | consumable | portions are used up | food, spice, oil |
| `0x4000000` | bonus against shields | damage to shields ×2 (**verified**), to buildings ×1.1 | axes |
| `0x8000000` | penalty with shield | changes nothing for soldiers, see [combat](combat.md#14-awkward-grips) | staffs, spears |
| `0x10000000` | not on horseback | | pike, pavises |
| `0x20000000` | civilian; ranged weapon: the next item is its melee form | worn where a mission wants civilian clothes | ordinary clothes, javelins |
| `0x40000000` | head: fitted to the head; polearm: held further back | | helmets, lances |
| `0x80000000` | head: hides the head; polearm: can be couched | | closed helmets, lances |
| `0x100000000` | crush through | may break a block, see combat | maul, hammers |
| `0x400000000` | remove after use | not refilled | |
| `0x800000000` | unbalanced | every guard after a blow is 0.07 s late, see [combat](combat.md#a-guard-instead-of-a-blow) (**Verified**) | maul, two-handed axes |
| `0x1000000000` | covers the beard | | turban, mask |
| `0x2000000000` | not picked up from the ground | | |
| `0x4000000000` | can knock down | a chance to throw people to the ground | maces, hammers |

`0x100000000000` is extra penetration, **Verified**, see [combat](combat.md#2-what-armor-leaves). Known by name only, their bits are **Unknown** to us: has bayonet, thrust damage for the overhead blow, no friction, no gravity, pike (bracing), no blur, no reloading while moving, forced hand, hiding hair or parts of it, no agent sounds.

## 4. Capabilities

Bits that say which blows, parries, shots and ways to carry an item has.

- Thrust, overhead, left and right swing for one hand, two hands and polearms; swings from horseback; special forms for lances, spears and muskets.
- Shooting: bow, crossbow, pistol, musket. Throwing: stone, knife, axe, javelin. Knives and axes turn in the air. A stone leaves nothing behind.
- Reloading: pistol, musket.
- Parry forward, up, left and right for one hand, two hands and polearms. An item without them cannot block, and one with nothing else cannot strike.
- One of 23 ways to be carried, and whether the scabbard stays visible when the weapon is drawn.

### Where sheathed items sit

**Verified** in the original for all 23 ways: a prop with the same mesh, put where the row says, covered the item that somebody carried. No item of Native is carried as pistol, buckler, revolver or quiver at the front right; these were tried with items of our own.

How to read a row, which the same pictures decided against three other readings: start at the place of the bone with its axes, as `agent_get_bone_position` gives it. Move by the offset, in meters, along these axes. Then turn in the order of the row, each time round the axis of the item as it lies after the turns before, in the direction of `position_rotate_x` and its sisters with the same sign. "Shift" then moves the item along its own y axis; L is its length in meters.

| Way to carry | Bone | Offset | Rotations | Shift |
|---|---|---|---|---|
| sword, left hip | abdomen | 0.24, 0.10, 0.10 | y 88.2°, z −2.2 rad, x 0.12 rad, y −0.2 rad | |
| axe, left hip | abdomen | 0.21, 0.12, 0.14 | y 82.8°, z 1.0 rad, y 3.34 rad | −(L − 0.3) |
| mace, left hip | abdomen | 0.21, 0.12, 0.14 | y 82.8°, z 1.0 rad, y 3.34 rad | −(L − 0.1) |
| dagger, front left | abdomen | 0.04, 0.25, 0.15 | y 9°, z −2.5 rad, y −0.05 rad | |
| dagger, front right | abdomen | −0.04, 0.25, 0.15 | y −189°, z −2.5 rad, y 0.05 rad | |
| pistol, front left | abdomen | −0.07, 0.25, 0.15 | y 9°, z −1.5 rad, y −0.05 rad | |
| katana | abdomen | 0.23, 0.15, 0.23 | y −82.8°, z 1.5 rad, y −0.2 rad | |
| wakizashi | abdomen | 0.05, 0.19, 0.24 | y −126°, z 1.8 rad, y −0.2 rad | |
| bow case, left | abdomen | 0.25, 0.03, −0.10 | y −252°, x −0.25 rad, z −48.6° | |
| buckler, left | abdomen | 0.18, −0.10, −0.10 | y 126° | |
| quiver, front right | abdomen | −0.21, 0.15, 0 | y 82.8°, z −2.5 rad, y −0.2 rad | |
| quiver, right vertical | abdomen | −0.23, 0.05, 0 | y 82.8°, z 0.5 rad, y −0.05 rad, x 0.2 rad | |
| quiver, back right | abdomen | −0.05, 0.03, −0.19 | y 9°, z 1.1 rad, y 180° | |
| quiver, back | thorax | −0.05, 0.02, −0.17 | z 21.6° | |
| sword, back | thorax | −0.19, 0.29, −0.17 | z −147.6° | |
| axe, back | thorax | −0.19, 0.29, −0.17 | z 32.4°, y 180° | −(L − 0.3) |
| spear | thorax | −0.19, 0.29, −0.17 | z 32.4° | −0.67 |
| bow, back | thorax | −0.05, 0, −0.19 | z −32.4°, y −90° | |
| crossbow, back | thorax | 0.19, 0.34, −0.155 | z −32.4°, y 81°, z 0.1 rad | −(L + 0.5) |
| kite shield | thorax | −0.19, 0.04, −0.18 | y 189°, z 63° | |
| round shield | thorax | −0.22, −0.06, −0.20 | y −179.82°, z 63° | |
| board shield | thorax | −0.06, 0.18, −0.20 | y −189°, z 90° | |
| revolver, right | right thigh | −0.10, 0, 0.05 | y −90°, z 54°, y −0.1 rad | |

Warhorn places them by this table (`crates/warhorn_mission/src/carry.rs`). The original draws a quiver or shield only on people who also have a weapon for it, and so does Warhorn. **Verified** from behind with nine sets of weapons, in the hand and put away:

| Who also has | Shield | Arrows | Bolts |
|---|---|---|---|
| nothing else | no | no | no |
| a sword for one hand, a sword or spear for one hand and two, javelins | yes | no | no |
| a sword or glaive that **needs** both hands | no | no | no |
| a bow | no | yes | no |
| a crossbow | no | no | yes |

So a shield shows only on those who have a weapon that leaves a hand for it. It makes no difference whether the weapon is in the hand.

## 5. Modifiers

A modifier changes the name, the price and the statistics of one piece. `Data/item_modifiers.txt` gives the order, name, price factor and rarity (**Verified**, 43 records); the effects are in the engine and cannot be changed by a module. The number of a modifier is its line, counted from 0.

An item lists the modifiers it may get at random. Scripts may give it any other.

| No. | Modifier | Price | Effect (**Source**) |
|---|---|---|---|
| 0 | plain | 1.0 | |
| 1 | cracked | 0.5 | weapon: damage −5; armor −4; shield: hit points −56, resistance −4 |
| 2 | rusty | 0.55 | damage −3; armor −3 |
| 3 | bent | 0.65 | damage −3, speed −3; ammunition: damage −3 |
| 4 | chipped | 0.72 | damage −1 |
| 5 | battered | 0.75 | armor −2; shield: hit points −26, resistance −2 |
| 7 | crude | 0.83 | armor −1 |
| 10 | fine | 1.9 | damage +1 |
| 13 | balanced | 3.5 | damage +3, speed +3 |
| 14 | tempered | 6.7 | damage +4 |
| 17 | masterwork | 17.5 | damage +5, speed +1, requirement +4 |
| 18 | heavy | 1.9 | weapon: damage +2, speed −2, requirement +1; horse: armor +3, charge +4, hit points +10 |
| 19 | strong | 4.9 | damage +3, speed −3, requirement +2 |
| 21 | tattered | 0.5 | armor −3 |
| 22 | ragged | 0.7 | armor −2 |
| 24 | sturdy | 1.7 | armor +1 |
| 25 | thick | 2.6 | armor +2; shield: hit points +47, resistance +2 |
| 26 | hardened | 3.9 | armor +3 |
| 27 | reinforced | 6.5 | armor +4; shield: hit points +83, resistance +4 |
| 29 | lordly | 11.5 | armor +6 |
| 30 | lame | 0.4 | horse: speed −10, maneuver −5 |
| 31 | swaybacked | 0.6 | horse: speed −4, maneuver −2 |
| 32 | stubborn | 0.9 | horse: hit points +5, requirement +1 |
| 33, 34 | timid, meek | 1.8 | horse: speed as `module.ini` says, 0 in Native |
| 35 | spirited | 6.5 | horse: speed +2, maneuver +1, charge +1 |
| 36 | champion | 14.5 | horse: speed +4, maneuver +2, charge +2, requirement +2 |
| 37–41 | fresh, day-old, two days old, smelling, rotten | 1.0 to 0.05 | food, see below |
| 42 | large bag | 1.9 | number +13%, rounded to the nearest, at least +1 (**Verified**) |

- An armor modifier counts for each part that the piece protects. **A part with 0 stays at 0. Verified**: blows of 40 did 35.8 on average without armor, 36.5 with a modifier of +6 on a coat with 0, and 32.9 with a coat of 6. Modifiers count for soldiers as well.
- A requirement of 0 stays 0.
- **Large bags** made of 1, 3, 5, 7, 9, 10, 11, 12, 20, 30, 40, 50, 60, 100 and 200 arrows 2, 4, 6, 8, 10, 11, 12, 14, 23, 34, 45, 56, 68, 113 and 226, and of 4 and 100 javelins 5 and 113, for soldiers and heroes alike. The 15% of the guide is wrong. Bolts and bullets follow the same rule: 1, 3, 5, 9, 11, 12, 20, 29, 40, 60 and 100 of them made 2, 4, 6, 10, 12, 14, 23, 33, 45, 68 and 113.
- Without effect: 6 poor, 8 old, 9 cheap, 11 well made, 12 sharp, 15 deadly, 16 exquisite, 20 powerful, 23 rough, 28 superb. Modules use them for their own purposes.
- Warhorn applies these numbers. It leaves a part with 0 at 0.

### Wear

- A horse that falls under its rider in a battle may become lame or die, by a chance in the engine. A lame horse in the inventory recovers; the guide connects this with wound treatment. The numbers are **Unknown**.
- A broken shield may lose a good modifier or get a bad one. The rule is **Unknown**.
- Fresh food grows older by a daily trigger of the module, so the engine does nothing.

## 6. Inventory

| Slot | Holds |
|---|---|
| 0–3 | weapons, shields, ammunition |
| 4, 5, 6, 7 | head, body, feet, hands |
| 8 | horse |
| 9 | food; switched off by `disable_food_slot` |
| 10 and up | the bag |

In all 96 slots. The inventory skill adds 6 slots per level.

## 7. Books and food

- **Books to read** are handled by a trigger of the module while the party rests.
- **Books of reference** work while they are in the inventory: the engine asks `game_get_skill_modifier_for_troop`. See [triggers-and-callbacks.md](triggers-and-callbacks.md#not-used-by-warhorn-yet).
- What food does to the morale, and how much is eaten, is in the scripts.

## 8. Things on the ground

Measured on 2026-12-25 with `script reference <folder> --hands` (`hands-1.174.log`), for the player on foot and for soldiers.

- **Dropping (G)** takes one thing at once: the weapon in the hand, then with the next press the shield. It lies under the feet, not in front of them. Whoever drops a bow or crossbow drops **all** its ammunition too, two quivers with a bow; these fall about 1 m away, each in another direction. **Javelins could not be dropped**: G did nothing in two runs, with javelins made for the test like those of Native. The rest is **Verified**.
- **Picking up (F)** needs a look at the thing. Then its name appears in the middle of the screen, still from 5 m away, and below it "Equip" when it is near enough. **Verified**: near enough at 1, 1.5, 2 and 2.5 m, too far at 3, 4 and 5 m, along the ground. Looking straight ahead at a thing 0.8 m before the feet does nothing. A message says "Picking up ...". The thing is in the hand at once; ammunition goes into a slot, and the bow stays in the hand.
- It takes the first empty slot of the four. **With all four taken there is no name, no "Equip", and F does nothing**: nothing is exchanged. A second shield is taken as well: it goes to the arm, and the first one keeps its slot. **Verified**.
- **The fallen leave what is in their hands**: the weapon, the shield on the arm, and with a bow its arrows too. What is sheathed or on the back stays with them, a shield on the back as well (3 cases). **Verified** with 64 fallen in 8 missions: all 85 things in the hands lay there, and nothing else but the arrows of the 8 archers. It made no difference whether they were put there by a script or came through an entry, were friends or enemies, struck down by the player or by a script, killed or stunned (3 of them), whether they carried items of Native or of the test, whether they fell after 1 or 5 s, or whether the mission had the flags of a battle.
  - The things come 2.6 to 6.5 s after the deadly hit, mostly after 3.1 s. Until then scripts find them on the fallen, from then on nothing at all. They lie where the hand is, so a weapon seems to be held still, up to 2 m from where the person stood.
  - The player takes them like all others: "Equip" and F gave the sword of one and the shield of another. The user of this project saw the same with the club of a looter in the unchanged game.
  - They go 45 s later with `mission_object_prune_time` = 45. **Verified**, so in Native after 180 s.
  - An earlier version of this section said that the fallen leave nothing. The tests behind it were wrong: they counted with operations that do not see these things, and the weapon lay out of reach.
- **Soldiers did not pick anything up.** For 25 to 30 s none of 20 took what lay 1, 3 or 7 m ahead (a sword, shield, arrows, javelins, great sword), nor what a friend left who died there: in 6 cases a sword and a shield lay 4 to 9 m from where they had started, for 20 s. The enemy was 6 or 25 m away and did nothing; 12 of the 20 had no weapon at all. **Verified** in a mission without flags. That they never do in a real battle is a **Hypothesis**.
- `scene_spawned_item_get_num_instances` and `_get_instance` count what scripts placed and what the player dropped, but **not** what the fallen left. `try_for_prop_instances` with −1 as the kind and a sort as the third value lists each: 7 what scripts placed, 9 what the fallen left. **Verified**.
- Whether riders can pick up, and whether anybody sees arrows that stick in the ground as things to take, is **Unknown**.
- Things on the ground disappear after `mission_object_prune_time` seconds (180); 0 keeps them. **Verified** for what the fallen leave; the same for arrows that were shot is **Source**. Things that scripts put there stay.
- Warhorn drops weapons and lets them be picked up, see [differences.md](differences.md#weapons-in-hand-things-on-the-ground-and-kicks). What fighters drop and arrows that stick in the ground or in things go after this time.
- In multiplayer the number of props limits the number of items. This does not matter to us.
