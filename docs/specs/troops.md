# Troops, skills, experience and looks

[How to read the marks](README.md#how-sure-we-are).

## 1. A record

Name, plural, picture for conversations, flags, scene and entry point where a hero stands, faction, two upgrades, up to 64 items, attributes and level, proficiencies, skills, two face codes.

### Flags

Matched with the troops of Native.

| Bits | Meaning | Mark |
|---|---|---|
| `0xf` | skin: 0 man, 1 woman, more in other modules | **Verified** |
| `0x10` | hero | **Verified** |
| `0x20` | inactive: chests and markers, never dressed | **Verified** (17, all chests and the like) |
| `0x40` | cannot be killed; no effect any more | Source |
| `0x80` | always dies, never only wounded | Source |
| `0x100` | cannot be captured; no effect any more | Source |
| `0x400` | mounted: rides on the map | **Verified** |
| `0x1000` | merchant: keeps what it gets, wears only its first equipment | **Verified** (295) |
| `0x8000` | the face is drawn at the start of a campaign | **Verified** (308, nameless heroes) |
| `0x100000`, `0x200000`, `0x400000`, `0x800000` | boots, armor, helmet, gloves guaranteed | Source, users fit |
| `0x1000000` | horse guaranteed | **Verified** |
| `0x2000000` | shield guaranteed | Source, users fit |
| `0x4000000` | ranged weapon guaranteed | **Verified** |
| `0x8000000` | polearm guaranteed | Source |
| `0x10000000` | cannot be given to another party, unless it is an enemy prisoner | **Verified** (player, companions) |

"Guaranteed" means that the troop surely gets one if it owns one; otherwise there is a chance.

Class and group follow from the flags; we [measured](../PLAN.md#stage-11-combat) that in 1.174. The guide was not sure which of the two flags makes cavalry: it is both together.

## 2. Attributes, skills, health

| | |
|---|---|
| Strength | +1 health, a fifth of a point of damage |
| Agility | 5 points for proficiencies, faster running |
| Intelligence | one skill point |
| Charisma | +1 to the size of the party (by script) |

- **Health** = 35 + strength + 2 × ironflesh. **Verified.**
- Attributes go up to 63, skills to 15; Native stops at 10.
- A skill can be raised to a third of its attribute, rounded down. `attribute_required_per_skill_level` changes the 3.

### Missing points are given out at the start of a campaign

When a campaign begins, the engine counts the points of every troop. If there are fewer than its level allows, **it spends the missing ones at random**. **Verified** in 1.174 by writing down all 1072 troops of Native after the start of five campaigns:

- attributes: up to **20 + level** in all. The files have 16 to 20 for most troops, whatever their level;
- skills: up to **3 + level** in all, evenly among the 42, the unused ones included. Results stay mostly below a third of the attribute: 94% of the raised ones do;
- a troop of level 0 counts as level 1. Troops with more points keep them. Proficiencies are not touched.

1006 troops have exactly this number of attribute points and 1057 this number of skill points. The others are lords and ladies, whom scripts change at the start, and a few more.

**The draw is the same in every campaign**: only 66 to 71 troops differed from one campaign to another, all of them lords or others that scripts change. So the original always has the same stronger troops. Intelligence does not count.

In the files of Native 863 of 1041 troops above level 1 have fewer attribute points than their level allows. So **almost every troop of the original is stronger than `troops.txt` says**: a Swadian knight gets 28 more attribute points. This is also why knights in our measurement had path-finding that is not in the files.

**Unknown:** the generator behind the draw, so we cannot reproduce who gets which skill, but the logs have the results for Native.

Warhorn gives the points out in the same way, with a draw of its own (`crates/warhorn_world/src/troops.rs`).

### Skills

Numbers are fixed for the skills that the engine uses. Each is a place in the list of 42 of the module; 18 of them are unused.

| No. | Skill | Counts for | Effect |
|---|---|---|---|
| 0 | trade | party | prices, by script |
| 1 | leadership | leader | size of the party, morale, wages −5% per level, by script |
| 2 | prisoner management | leader | prisoners per level, by script |
| 7 | persuasion | person | by script |
| 8 | engineer | party | by script |
| 9 | first aid | party | heroes get back 5% per level of the health lost in a mission |
| 10 | surgery | party | 4% per level that somebody who would die is only wounded |
| 11 | wound treatment | party | heals 20% faster per level |
| 12 | inventory management | leader | +6 slots per level |
| 13 | spotting | party | sees 10% further per level |
| 14 | path-finding | party | 3% faster per level. **Verified** |
| 15 | tactics | party | advantage in battle, by script |
| 16 | tracking | party | tracks tell more |
| 17 | trainer | person | daily experience for those of lower level: 0, 4, 10, 16, 23, 30, 38, 46, 55, 65, 80 for the levels 0 to 10 |
| 22 | looting | party | 10% more loot per level |
| 23 | horse archery | person | smaller penalties for shooting and throwing from horseback |
| 24 | riding | person | better horses, faster and more agile |
| 25 | athletics | person | runs faster |
| 26 | shield | person | 8% less damage to shields per level. Neither faster nor larger shields, see [combat.md](combat.md#4-speed-of-weapons) |
| 27 | weapon master | person | limit of proficiencies, see below |
| 33 | power draw | person | 14% per level, up to 4 levels more than the bow needs |
| 34 | power throw | person | 10% per level |
| 35 | power strike | person | 8% per level |
| 36 | ironflesh | person | +2 health per level |

Skills **count for** a person, for the leader only, or for the party: then the best hero who is healthy enough counts, and the leader's own level adds a bonus of 0 for level 0–1, 1 for 2–4, 2 for 5–7, 3 for 8–9 and 4 for 10. A party skill can thus reach 14.

Healthy enough means: health of at least `hero_wounded_treshold` (15), for the player `player_wounded_treshold` (5). **These are points of health, not percent. Verified** by the skill of the party: the player counted from 5 points on, a hero with 40 health from 15 points on (37%), and one with about 118 health at 16 points (13%) but not at 14. The guide says that the same decides who takes part in a battle. Warhorn reads both keys so.

Flags of `skills.txt` (**Verified** by the users): low two bits the attribute (0 strength, 1 agility, 2 intelligence, 3 charisma), `0x10` counts for the party, `0x100` unused.

### Proficiencies

- One-handed, two-handed, polearms, archery, crossbows, throwing, firearms. At most 699.
- Points of a new level can raise one up to the limit of weapon master: 60 for level 0, 40 more for each level. Practice goes on above it, but much slower.
- What one point is worth falls with the proficiency *p*: it adds 140 / (*p* + 70), and each time that *p* has passed another multiple of 50 only 0.65 times that. Above the limit *L* of weapon master the gain is also multiplied by 20 / (*p* − *L* + 20). Fractions add up from one point to the next; the game shows the whole number. **Verified**: 720 of 720 values of 1.174 are exactly these, from 10 to 480 with weapon master 0 to 10.
- Practice gives more for hard hits and for strong enemies, and for ranged weapons for hard shots. The formula is **Unknown**.

## 3. Experience

### Levels

The engine has a fixed table of what is needed for each level. The table of the guide has all of them; its values for 33, 51 and 60 agree with our measurements. **Source**, levels 52 to 59 included:

| Level | Experience | Level | Experience | Level | Experience |
|---|---|---|---|---|---|
| 51 | 14 051 314 | 56 | 42 929 679 | 60 | 160 204 600 |
| 52 | 17 569 892 | 57 | 53 668 349 | 61 | 320 304 600 |
| 53 | 21 968 215 | 58 | 67 091 786 | 62 | 644 046 000 |
| 54 | 27 466 219 | 59 | 83 871 183 | 63 | 2 050 460 000 |
| 55 | 34 338 823 | | | | |

We measured 160 204 608 for level 60: the nearest number that a 32-bit float can hold. So the original keeps the table in floats. The numbers above need the same rounding.

### Who gets what

- A defeated enemy is worth (level + 10)² / 10, without the fraction. **Verified** for the player and for heroes, levels 1 to 45, and Warhorn does the same.
- Fights among teams of the arena kind give a tenth of it. **Verified.**
- The result is multiplied by `player_xp_multiplier` for the player (2), `hero_xp_multiplier` for companions (2) and `regulars_xp_multiplier` for soldiers (3).
- The message shows (level + 10)² / 5 − 1 for the player, which fits the multiplier of 2.
- A soldier learns by himself during the battle, and his stack gets it afterwards.

### Upgrades

A soldier may have one or two upgrades. What each needs is asked from `game_get_upgrade_xp`. In Native the script takes 30 + 0.6% of the experience needed for the level three above, and twice that for a range of bandit troops. **Verified** in the script.

## 4. What a soldier takes into battle

**Verified** in 1.174 with 696 or 694 soldiers of each of 26 kinds, who own a few things each. The numbers are the lines of `formulas-1.174.log` and `formulas-more-1.174.log` whose kinds begin with "owns", and those of `outfits-1.174.log` with about 695 soldiers of each of 42 more kinds.

A soldier wears at most one helmet, armor, pair of boots, pair of gloves and horse, and up to four things in his weapon slots. For each of these places the game looks at what he owns that fits.

### Which things

What the slots of soldiers show, in the order of the slots:

| Slot | What is there |
|---|---|
| first | a bow, crossbow or gun, or thrown weapons: always if a ranged weapon is guaranteed, else by chance. Guns come before everything else, even if they are the cheapest. There is never a second bow, crossbow or gun |
| the next | ammunition for it, always |
| the next | a shield, always if guaranteed, else by chance, but **only if a weapon in an earlier slot leaves a hand free**. Thrown weapons do, and all others without the property "two hands". So the shield may also come one slot later, after a polearm or sword |
| the next | a polearm, always if guaranteed, else by chance |
| the next | a one-handed or two-handed weapon, always. Who owns none gets his polearm here for sure |
| what is left | by chance: thrown weapons, another one-handed or two-handed weapon, more ammunition. How often, see [below](#what-comes-on-top) |

- A place that gets nothing is not left open: the next thing takes the slot.
- Heroes leave no slot free as long as something fits: a hero with a bow, two quivers and a sword took all four, every time, and one with three swords and javelins too.
- An axe for both hands and a guaranteed shield: all 696 soldiers had the axe and none the shield.

| Owns | What they wore |
|---|---|
| three swords | 46% one, 51% two, 4% all three |
| bow, crossbow, pistol, sword | 44% pistol, 20% bow, 19% crossbow, 17% sword only |
| the same, ranged weapon guaranteed | 100% pistol, which was the cheapest of the three |
| bow, two quivers, sword, ranged weapon guaranteed | 39% took both quivers |
| a spear only, not guaranteed | 100% the spear |

### Which of several

Expensive pieces are more frequent, but not certain. **Law:** the most valuable piece of *n* is worn with a chance of 1.7 / (*n* + 3), or 1.7 / *n* if the piece is guaranteed, at most 1. Without a guarantee it can happen that nothing is worn; with one, something always is. The others follow in the order of their value, each with the same chance if no more valuable one was taken.

| Owns | Wears the most valuable, original | Law |
|---|---|---|
| one coat | 44% | 42.5% |
| two hats | 34% | 34% |
| four coats | 23 to 25% | 24.3% |
| four coats, guaranteed | 39 to 45% | 42.5% |
| two spears, guaranteed | 83 to 86% | 85% |

- **The chances of the pieces are not independent of each other.** The law is right for the most valuable piece only; the others are worn more often than independent chances would give, and fewer soldiers go without. How the chances are linked is **Unknown**, but this is what comes out, in percent of the soldiers:

| Coats owned | Dearest | 2nd | 3rd | 4th | 5th | 6th | None |
|---|---|---|---|---|---|---|---|
| 1 | 41 | | | | | | 59 |
| 2 | 36 | 24 | | | | | 40 |
| 3 | 28 | 26 | 25 | | | | 22 |
| 4 | 23 | 24 | 25 | 22 | | | 6 |
| 5 | 19 | 23 | 21 | 20 | 5 | | 12 |
| 6 | 21 | 16 | 19 | 19 | 5 | 5 | 15 |
| 1, guaranteed | 100 | | | | | | 0 |
| 2, guaranteed | 87 | 13 | | | | | 0 |
| 3, guaranteed | 56 | 28 | 16 | | | | 0 |
| 4, guaranteed | 42 | 25 | 26 | 7 | | | 0 |
| 5, guaranteed | 34 | 25 | 26 | 15 | 1 | | 0 |
| 6, guaranteed | 27 | 27 | 25 | 19 | 2 | 0 | 0 |

- Each line has about 700 soldiers, those with four coats 2094, so a number is exact to about 2 (with four coats to 1). Spears, shields and the first sword of a soldier follow the same lines within that, and so do quivers and thrown weapons.
- **What a guarantee gives when chance has chosen none is the cheapest piece.** **Hypothesis**; it fits the lines with 2 and 3 pieces, where the cheapest has what is left. With more pieces chance nearly always finds one before.
- The order in the list of the troop does not matter if the values differ: with the dearest coat first or last the shares are the same.
- Different kinds of equipment are linked too. Of 663 soldiers with two hats and two coats, none of them guaranteed, only 2 wore neither, where independent chances would give 16%. How is **Unknown**.
- Of two pieces with the same value the first in the list of the troop goes first: a bow before javelins of the same price was worn first by 95% of the soldiers, and the javelins by 96% when they stood before the bow.
- **Heroes always wear the most valuable piece.** 696 of 696.
- **What counts is what the troop owns now**, not what is in `troops.txt`. **Verified** with coats: soldiers whose troop got a dearer coat from `troop_add_item` wore it in 84% of the cases (two guaranteed pieces: 87%), and nobody wore one that `troop_remove_item` had taken away.
- For heroes it was the same: they wore the dearer coat at once, with `troop_equip_items` and without. These were heroes that a script puts into a scene. The player and companions, whose equipment the player chooses, were not looked at: **Unknown**.
- Heroes put on civilian clothes only if the mission wants it, and leave closed helmets off where it says so. **Verified.** Whether soldiers do is **Unknown**: only one was looked at for each case.
- **The property "primary"** (`0x400000`) does not change what is taken along: dear swords, bows and spears without it were taken first as often as others. On top of such a sword a cheap ordinary one was taken by 38% and not by 50%; whether the property or the price does this (it cost eight times as much, not twice) is **Unknown**. The property changes what is held. One soldier of each kind stood before an enemy for nine seconds: with only a sword that is not primary his hand stayed empty; one with an ordinary spear or sword too held the one that is primary; a bow that is not primary was drawn all the same. All weapons of soldiers in Native have the property, so this matters for other modules only.

### What comes on top

After the first piece of a kind, more of the same kind may take the slots that are left. **Verified** for swords and quivers; the numbers are the mean of both, which are at most 6 points away from it. What was taken on top of the first piece, in percent of those who had this first piece:

| Owns | First piece | Nothing more | One more | Which | Two more |
|---|---|---|---|---|---|
| 2 | dearest | 50 | 50 | the cheaper one | |
| 2 | 2nd | 100 | | | |
| 3 | dearest | 49 | 43 | almost always the 2nd | 9 (quivers 0, for there is one slot only) |
| 3 | 2nd | 2 | 98 | the 3rd | |
| 3 | 3rd | 100 | | | |
| 4 | dearest | 49 | 49 | the 2nd twice as often as the 4th | 2 |
| 4 | 2nd | 36 | 62 | the 3rd | 2 |
| 4 | 3rd | 39 | 61 | the 4th | |
| 4 | 4th | 100 | | | |

- On top of a sword or a quiver come only cheaper ones. So whoever begins with the cheapest has just one.
- With five swords 8% of those with the dearest had nothing more, 65% one and 26% two. After the 2nd 65% had nothing more and 34% the 3rd, after the 3rd 64% nothing and 35% the 4th, after the 4th 97% nothing.
- One bundle of thrown weapons beside a bow: 32% of those who had the bow took a cheaper one, 38% one of the same price, and nobody a dearer one. Several bundles, and other weapons than the bow, were not looked at: **Unknown**.
- Thrown weapons on top of other thrown weapons may also be dearer ones: 46% carried the only bundle they own, 62% at least one of two (17% both) and 79% at least one of three (17% two of them, hardly ever all).

Warhorn draws by this (`crates/warhorn_world/src/loadout.rs`); where nothing is known, with estimates that [differences.md](differences.md) lists.

### The seed of a soldier

The draw of face and equipment depends on a number, called DNA, so that the same soldier looks the same again. A script can give it with the visitor. **Verified**: visitors with the same number wore exactly the same, those with other numbers something else. Without a number from a script 12 soldiers at 12 entries had the same armor and weapons when the mission ran a second time, and 8 of them the same hat too. So the place decides, and something small changes from one mission to the next. What that is, is **Unknown**.

If a module has exactly two skins, the original makes only 16 faces for men and 16 for women, whatever the DNA says. With any other number of skins each face is its own. **Verified** in 1.174 with 14 soldiers who had 14 different face codes. With the two skins of Native four pairs of them looked the same, and hair and beards were not those of the codes. With a third skin all 14 differed, and every one had the hair and the beard of his code.

## 5. Faces

- A face code has 256 bits. Its layout is in [PLAN.md, 3.4](../PLAN.md#34-module-text-files).
- Heroes have one face. **Soldiers have something between the two codes of their troop. Verified** with 696 recruits (the lines `WHFACE` of `formulas-1.174.log`): none of their 19 488 keys lies outside the two of the troop, and neither do hair, beard, texture and age.
  - Every key is drawn for itself. In the middle of its range it is most frequent: of the keys that may go from 0 to 7, 1, 8, 17, 24, 24, 16, 9 and 1% had the values 0 to 7.
  - Hair, beard, texture and age are drawn evenly, but the first and the last value only half as often as the others, as if a fraction had been rounded.
- Heroes with the flag for drawn faces get theirs at the start of the campaign. That it is drawn in the same way is a **Hypothesis**.

## 6. Skins

Up to 16. A record has: flags, body, left calf, left hand, head, keys of the face, hair, beards, their textures, face textures, voices, skeleton, scale, two particle systems for blood, limits between keys. **Verified** to the last token.

- **Morph key.** The flags of the record, not its place in the list, say which frame of a body armor is worn. 0 is the ordinary shape, 1 the frame with time 10, the shape for women. In Native skin 1 has it, in Diplomacy the skins 1 and 2 (**Verified** in both files; 191 and 10 troops of Diplomacy have them). The guide knows more keys, up to time 70, for skins with a build of their own; their numbers in the flags are **Unknown**, and neither module uses them. See [resources.md](resources.md#3-vertex-animation). It works for body armor only; without such a frame the ordinary one is used.
- **Scale** multiplies skeleton, hit boxes and all meshes. Shorter people take faster steps. In the original missiles that stick in them are scaled too, and scales above 1 trouble the bodies of the dead.
- **Voices:** 0 dies, 1 is hit, 2 strikes, 3 strikes hard, 4 shouts at the enemy when near or after a run, 5 not used, 6 cheers, 7 is stunned. All for people on foot. Women in Native have only 0, 1 and 4, so they do not cheer.
- The two skeletons have fixed bones. The order is used by number everywhere in the original: 9 is the head, 13 and 18 the hands, 14 and 19 the held items, 1, 2, 4 and 5 the legs that count for damage.

## 7. Pictures in conversations

If a troop has a picture, conversations show this mesh instead of the person: flat, from the front, stretched over the window. The first speaker's picture stays for the whole conversation. **Source.** Native has none.
