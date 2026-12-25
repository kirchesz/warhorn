# Actions and animations

[How to read the marks](README.md#how-sure-we-are). For skeletons and keys see [PLAN.md, 3.1](../PLAN.md#31-brf-meshes-materials-animations-collision).

An *action* is a record of `actions.txt`: capability flags, master flags and one or more sequences. The engine starts actions by their number, so their order is fixed: 670 in both modules. Unused places at the end of the human and the horse list are meant for modules.

## 1. A sequence

| Field | Meaning |
|---|---|
| duration | seconds; more is slower |
| resource, first and last frame | runs backwards if the first is the larger one |
| flags | blending in, repeating, sounds, see below |
| sound times | up to four moments, each a fraction of the duration in 8 bits |
| displacement | moves the agent at the end, only with the flag for it |
| ragdoll delay | when a dying body goes limp. Below 0.01 means 0.5 s. Above 2 s the body freezes in the animation, because the original forgets the dead after 2 s |

Several sequences are variants; one is drawn. If parts of an action chain have variants, they may not fit each other.

## 2. Priority

An action can only interrupt one of lower priority. The priority is the low byte of the master flags. **Verified:** the values in the files form exactly these groups.

| Value | Actions | Value | Actions |
|---|---|---|---|
| 0 | standing, walking, running | 60 | reloading |
| 1 | the end of a swing | 64 | mounting, dismounting, cheering, rearing with a rider |
| 2 | jumping, riding | 70 | drawing and sheathing |
| 10 | readying and releasing | 74 | the horse rears |
| 12 | breaking off a blow | 80 | being hit |
| 14 | blocking | 81 | falling from the horse |
| 15 | parried, blocked, throwing | 95 | dying |
| 33 | kicking, landing | | |

- Some actions go over to the next one in the list by themselves, whatever its priority. Releases do this with their "continue" action.
- One flag starts an action at once and breaks off what is running, another starts it anew if it is already running.

## 3. Flags

Capability flags. Values with "Verified" were matched with the actions that have them.

| Value | Meaning | Mark |
|---|---|---|
| `0x1` | runs in step with the horse | **Verified** (riding) |
| `0x2` | lies on the slope of the ground | **Verified** (falls) |
| `0x100` | plays on the lower body | Source |
| `0x200` | the right arm follows the look | Source |
| `0x400` | plays on the whole body | Source |
| `0x1000` | has versions for looking up and down, 100 frames before and after | **Verified** (blocks with a shield) |
| `0x2000`, `0x4000`, `0x8000` | locks the camera; displaces; ignores the slope | Source |
| `0x10000`–`0x80000` | thrust, right swing, left swing, overhead | **Verified** (names of the actions) |
| `0x100000`, `0x200000` | aims up and down as with a bow, as with a sword | **Verified** for the bow, Source for the other |
| `0x4000000` and up | bits of the time over which it blends, and others | **Unknown** |

Master flags, known by name: play once, keep the last frame, uses the speed of the weapon, uses the speed of the shield (`0x400000`, **Verified** by the blocks), uses inertia, hides the weapon, limits for riders.

Flags of a sequence: `0x10000000` repeats, the low byte is the time for blending in (**Hypothesis** 1/30 s). Others take over the progress of the walk or of standing, so that legs do not jump when the action changes; make the sound of steps; make a sound of their own; or hold the item in the left hand (muskets).

### How far riders turn

A rider can strike only within limits around the direction of the horse; positive is left.

| Action | Left | Right |
|---|---|---|
| bow | 180° | 29° |
| throwing | 160° | 74° |
| crossbow | 143° | 86° |
| thrust | 138° | 86° |
| swings, overhead, blocks | 115° | 115° |
| pistol | 57° | 172° |
| couched lance | 43° | 37° |

**Shots** are partly verified with computer players on horses that stood still, by where their missiles really flew:

| Weapon | Exact up to, left | Exact up to, right | Beyond the limit |
|---|---|---|---|
| bow | 170° | 20° | on the right the arrow flew at 24 to 42° |
| javelin | 160 to 170° | 75° | |
| crossbow | 130° (the table has 143°) | 80 to 87° | on the left at 128 to 135°, on the right at 65 to 76° |
| pistol | 50° | 140 to 150° (the table has 172°) | on the left at 45 to 58° |

**A shot beyond the limit is not refused**: the rider shoots, and the missile flies near the limit. So a mounted archer misses whoever is on the right.

**Blows, blocks and lances** are **Verified** with computer riders on horses that stood still, who looked all the way round. The weapon was followed as seen from the horse (`rest-1.174.log`):

| Action | Follows the look up to, left | Up to, right | Where the weapon points at the limit |
|---|---|---|---|
| thrust with a sword, spear or lance | 137 to 138° | 86 to 87° | where the rider looks |
| swing from the left or right, one hand and two | 115 to 120° | 115 to 120° | where the rider looks |
| overhead | about 115° | about 115° | two thirds of it, 65 to 88° |
| block with a sword, a glaive or **a shield** | 111 to 117° | 111 to 117° | two thirds of it, about 76° |
| couched lance | 43° | 37° | where the rider looks |

- **Beyond the limit** the weapon stays at the limit that is nearer, and changes to the other side behind the back. The blow is not refused.
- **The chest** makes two thirds of the turn for blows, blocks and lances, and all of it for shots. **The arms make the rest** for thrusts, swings from the side and lances. For blows from above and blocks they add nothing, so the weapon turns only as far as the chest.
- **Shields have no limits of their own.** The guide gives 172° to the left and 74° to the right for them, which was not seen.
- **A shield stops more than its direction says:** a rider who looked at the striker stopped thrusts from every side. Only straight ahead they hit the horse instead.
- With a glaive no swing can be made from horseback, only a thrust or a blow from above.

Warhorn has all these limits (`crates/warhorn_mission/src/battle/riders.rs`), see [differences](differences.md#crushing-riders-props-and-places-to-carry).

## 4. Sounds

Steps and hooves come from the flag for walking sounds; the engine picks the sound from who walks and whether there is water. The flag for a sound of its own works for a fixed list only:

| Action | First moment | Second moment |
|---|---|---|
| drawing a bow | arrow is taken | string is drawn |
| reloading a crossbow | begins | goes on |
| reloading a musket | begins | |
| falling, of people, riders and horses | body falls | |

## 5. Which action for which weapon

### Standing and moving

| Case | Who | Actions |
|---|---|---|
| 0 | nothing in the hands | plain names; `stand_unarmed` when alarmed |
| 1 | everybody else: one-handed weapon, anyone with a shield, thrown weapons, bow, pistol | `…_onehanded`, `…_single` |
| 2 | polearm without a shield; crossbow or musket | `…_staff`, `…_polearm`; crossbows have their own stand |
| 3 | melee weapon with the property "two hands" | `…_greatsword`, `…_twohanded` |

### Blocking

With a shield always the shield actions, without a weapon the fists, else by capability: one hand, two hands (`greatsword` for thrusts), polearm (`staff`). Each has the movement and a `_keep` action that holds it.

### Striking on foot

| Blow | Looked for in this order |
|---|---|
| thrust | two hands and polearm if there is no shield; else one hand, lance or musket if there is a shield or no polearm thrust |
| overhead | two hands and polearm without a shield; one hand; spear without a shield; musket |
| left, right | two hands and polearm without a shield; one hand |

A weapon with capabilities for both, such as a bastard sword, thus changes with the shield.

### Striking on horseback

| Blow | Capability | Action |
|---|---|---|
| thrust | one hand | `ready_thrust_onehanded_horseback` |
| thrust | lance | `ready_thrust_onehanded_lance` |
| **overhead** | one hand | `ready_overswing_onehanded` |
| left, right | swing from horseback | `ready_slash_horseback_left`, `…_right` |
| left, right | the same and polearm from horseback | `ready_slash_horseback_polearm_left`, `…_right` |

**Riders with one-handed weapons can strike overhead.** Warhorn allows it.

### Shooting

Each capability has a ready and a release action: bow, crossbow, pistol, musket, stone, knife, axe, javelin. Bows and thrown weapons load as part of getting ready; crossbows, pistols and muskets have an action for it, crossbows another one on horseback. With `use_phased_reload` muskets and pistols go on from the last completed step after an interruption.

`ready_bow_mounted` and `release_bow_mounted` are not used by this version of the original: riders use the ordinary ones.

## 6. Not known

How the upper and the lower body are blended, what the unused bits do, in which unit blending is, which actions follow a parry, how drawing and sheathing are chosen.
