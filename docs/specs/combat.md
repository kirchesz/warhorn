# Fighting

[How to read the marks](README.md#how-sure-we-are).

Everything here that is marked **Verified** was measured by us in version 1.174, most of it on 2026-12-23. The experiments are made by `script reference <folder>`, with `--formulas` for computer players, `--player` for the player and the speed of blows, and `--riders` for riders and what was left open; the numbers are in [docs/measurements](../measurements). The laws below are the simplest ones that we know to fit those numbers. In which order the original calculates is not part of this description, and where the order would make a difference that we could see, the text says so.

**The player** follows the same rules. Blows (power strike, strength, proficiency, polearm with a shield: 5 kinds, 94 hits) agree within 5%, arrows, bolts and javelins (5 kinds, 52 hits) within 2%, running exactly. The only difference found is the [speed of combat](#4-speed-of-weapons). Not tried by hand: riding, rain, armor and grips on horseback. Names in `code` are keys of `module.ini`.

## 1. Damage of a blow or shot

Before armor, damage is

> damage of the weapon (for shots plus that of the ammunition) × every factor below + strength / 5

A factor that does not apply is 1. Whether the holding time and the grip also count for the few points of strength cannot be told from our numbers.

### 1.1. How long it was held

A blow gains while the weapon is held back, for up to half a second, and loses again after that. **Javelins do not. Verified**: 117 hits by four kinds of throwers do the same within 0.5%, whether the action of drawing back lasted less than 0.6 s, up to 0.8 or up to 1.1 s; five that lasted longer, up to 6 s, did 2% more. Bows and crossbows were always shot as soon as they were ready, so whether waiting changes something there is **Unknown**. Time counts from the moment when the weapon is ready, 0.35 s after the order at a speed rating of 100.

| Held | at once | 0.1 s | 0.25 s | 0.35 s | 0.45 s | 0.65 s | 0.95 s | 1.25 s | 2.15 s |
|---|---|---|---|---|---|---|---|---|---|
| Damage, measured, two modules | 1.00, 1.00 | 1.05, 1.04 | 1.12, 1.12 | 1.18, 1.16 | 1.22, 1.22 | 1.20, 1.21 | 1.13, 1.14 | 1.09, 1.08 | 1.09, 1.07 |

**Law. Verified**, 0.65% off on average: the factor rises evenly from 1 to 1.25 at 0.5 s, falls evenly to 1.10 at 1.1 s and stays there. The top itself was not resolved; it lies between 0.45 and 0.65 s. Warhorn has this for blows.

### 1.2. Speed

Damage grows with the relative speed to the power of `melee_damage_speed_power` (2) or `missile_damage_speed_power` (1.9). **Verified.**

- **Missiles. Verified.** The relative speed is the speed at the hit divided by the speed **with which this missile started**. So a fast bow does not hurt more, and only the way through the air costs damage: an arrow that has 97% of its speed left keeps 0.97^1.9. With a power of 1 in a changed module the damage was that of 0.97^1.
- **Blows. Verified** with five modules that differ only in the power, 0, 1, 1.5, 2 and 4, and victims at 15 distances:
  - The power is **limited to 1 to 2**. 0 does what 1 does, and 4 what 2 does. In between it counts as it is.
  - The strength does not grow with the speed. With this, about 40 moments for each power, between 3 and 125 points of damage, agree on average within 2%.
  - For people who stand still, the relative speed depends on the moment of the hit. In the middle of a strike it is 1, and that is also the most.
  - A blow **from above** does 10% more than others, whatever the power.
  - The speed rating of the weapon hardly counts: 130 gives 1% more than 100, and 70 gives 4% less. We know no law for it; whoever leaves it out is at most 4% off.
  - How the two move adds to it, see below.

**The moment.** The time counts from the order to let go, in milliseconds **at a speed of the weapon of 1**: a weapon with 0.85 reaches each row at 1/0.85 of its time. It is the same table for one-handed weapons, two-handed weapons, polearms, on foot and on a horse, although a rider's strike lasts longer (0.7 s instead of 0.6 s). So the part of the strike that is over is not what counts. **Verified** with 1450 thrusts of two-handed weapons, polearms and riders with one-handed weapons, and 1013 blows from above on foot; in rows with at least 3 hits of each, the kinds of weapons differ by 0.02 at most.

| Thrust, ms | 50 | 83 | 117 | 150 | 183 | 217 | 250 | 267 | 283 | 300–450 | 467 | 483 | 500 | 517 | 533 | from 550 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| speed | 0.09 | 0.23 | 0.35 | 0.47 | 0.59 | 0.71 | 0.84 | 0.89 | 0.96 | 1 | 0.83 | 0.65 | 0.46 | 0.28 | 0.09 | 0 |

| From above, ms | to 200 | 217 | 233 | 250 | 267 | 283 | 300–350 | 367 |
|---|---|---|---|---|---|---|---|---|
| speed | 0 | 0.22 | 0.41 | 0.59 | 0.78 | 0.97 | 1 | 0.97 |

Later hits from above are too rare on foot to say more. About 1 hit in 100 came 500 to 620 ms after the order and still had a speed of 0.9; we do not know why.

**Swings from the side** have no such ramp: on foot they were at full speed whenever they hit, 150 to 450 ms after the order. What counts is **where the victim stands** as seen from the striker, who looks straight ahead:

| Damage, victim at | 75° left | 60° left | 45° left to 45° right | 60° right | 75° right |
|---|---|---|---|---|---|
| swing from the right, power of 2 | 0.17 | 0.36 | 1 | 0.83 | 0.17 |
| swing from the left, power of 2 | 0.17 | 0.83 | 1 | 0.34 | 0.18 |
| swing from the right, power of 1 | 0.17 | 0.74 | 1 | 0.75 | 0.16 |
| swing from the left, power of 1 | 0.16 | 0.73 | 1 | 0.74 | 0.17 |

**Verified** in two modules with 11 directions and 1981 hits. The sixth part at 75° is the same for both powers, so this is a factor of the damage and not a low speed. Between 45 and 75° it falls so steeply that the numbers at 60° differ between the modules; only their range is certain. Riders on standing horses lost nothing up to 114° to the side, but they looked at their victims. Riders who gallop past and look straight ahead did lose: about 13 swings that landed 283, 300 and 317 ms after the order, on victims beside the horse or already behind it, had 0.7, 0.84 and 0.96 of the speed before the movement was added.

**Fists** did 4 points from the side and with a thrust and 5 from above, with a strength of 10, at every moment.

**A blow that hits a horse and its rider does half to the rider.** **Verified** with 434 swings from the side: 0.51 of what somebody alone would have got. Blows from above and thrusts go on to the rider in the same way: five that reached both in the same frame did 0.48 to 0.60 to the rider of what they did to the horse, without its armor and the place that was hit. Three thrusts that reached the rider 17 to 50 ms later did 0.34 to 0.50 of the law. Who is hit alone, horse or rider, gets all. What a blow does that reaches two people who only stand close together was not tried.

**Movement.** What counts is how fast the two come closer:

> relative speed = the value from the tables + closing speed in m/s / 16

With a power of 1 the same speeds follow from the damage (1.60 and 1.59 for slashes and lances at 9.6 m/s), so it is the speed that grows. This is the same for a rider who gallops past, somebody who runs, and a rider who comes towards somebody who stands. **Verified** for thrusts, and for swings of riders from the side that hit in the first 335 ms:

| | closing speed, m/s | relative speed, measured | law | hits |
|---|---|---|---|---|
| lance from a horse, in the middle of the strike | 2.7, 5.4, 9.6 | 1.12, 1.28, 1.57 | 1.17, 1.33, 1.60 | 10, 16, 43 |
| slash from a horse | 2.7, 6.8, 7.8, 9.6 | 1.17, 1.41, 1.54, 1.62 | 1.16, 1.43, 1.51, 1.60 | 1, 1, 1, 23 |
| thrust of somebody on foot at a rider who comes | 4.1 | 1.24 | 1.26 | 13 |
| thrust of a runner, early in the strike | 2.9, 3.9 | 0.32, 0.54 | 0.33, 0.58 | 6, 4 |

Late thrusts at a rider who gallops towards somebody fall short of this law: at 9.6 m/s and from 450 to 500 ms, 12 of them had a speed 0.1 to 0.3 lower, and two at 533 ms did nothing. So few hits give no law.

So at a gallop of 9.6 m/s a blow does 2.6 times its usual damage. What somebody gets who strikes at a fighter who moves away was not measured; that the closing speed is then negative is a **Hypothesis**.

When the weapon turns away from the way of the horse, it gets less. What 1 m/s adds, by the time since the order:

| | up to 300 ms | 317 | 333 | 350 | 367 | 383 | 400–433 | 480 | 520 |
|---|---|---|---|---|---|---|---|---|---|
| slash from the right, victim to the right of the horse | 1/16 | 1/16 | 1/16 | 0.055 | 0.038 | 0.03 | | | |
| swing of somebody on foot at a rider who comes, 9.6 m/s | 0.03 at 300 | 0.045 | 0.055 | 0.043 | 0.008 | | | | |
| from above | 0.03 | 0.01 | 0 | -0.014 | -0.029 | -0.038 | -0.055 | -0.04 | -0.03 |

The row for people on foot comes from 137 swings with a power of 2 and of 1, which agree within 0.012 in every column with at least 3 hits of each. To read them in the log: such a swing hits **the horse and the rider together, and it is always the rider who gets half**, even where his line comes first; the head of a horse (bone 7, 107 in record 17) counts 1.2; the horse has an armor of 8.

**A chop from a galloping horse is therefore weaker than one from a standing horse**: at 9.6 m/s it has 0.46 of the speed when it lands 400 ms after the order, so a fifth of the damage. About 60 hits, single ones up to 0.05 off. From 350 ms on the row counts from a speed of 1; the values up to 317 ms are from chops at riders who came.

### 1.3. Skill, strength, horse and rain

What counts for which weapon. An empty field means that it was tried and changes nothing, except that power strike was only tried with melee weapons and the rest of the skills with the weapons that they are named after.

| | melee | bow | thrown | crossbow | pistol |
|---|---|---|---|---|---|
| proficiency, per 100 points | +15%, from 85% at 0 | the same | the same | | the same |
| its skill, per level | power strike +8% | power draw +14% | power throw +10% | | |
| strength, per 5 points | +1 point | +1 point | +1 point | | +1 point |
| on horseback | see [grips](#14-awkward-grips) | 80%, and 1.9 points more per level of horse archery | the same as bows | | not tried |
| in rain, however weak | not tried | 90% | | 75% | |
| in snow | not tried | | not tried | | not tried |

**Verified:** 51 kinds of shooters agree within 4%, most within 1%. Some of the numbers, with weapons of 100 for blows, and for shots with weapons of 60 and a proficiency of 450, which makes 60 × 1.525 = 91.5 before the random part (5% less on average, see [section 2](#2-what-armor-leaves)), what is lost on the way, and strength:

| | original | law |
|---|---|---|
| power strike 5, 10, against 0 | 1.39, 1.78 | 1.39, 1.78 |
| proficiency 20, 200, 300, against 100 | 0.87, 1.16, 1.31 | 0.88, 1.15, 1.29 |
| bow, power draw 0, 2, 4, 6, 10 | 84.5, 107.7, 131.5, 130.3, 130.2 | 84.2, 107.2, 130.3, 130.3, 130.3 |
| bow that needs power draw 3, archer with 5, 7, 10 | 141, 166, 166 | 142, 165, 165 |
| javelin, power throw 0, 5, 10 | 84.4, 125.5, 166.4 | 84.2, 125.3, 166.5 |
| bow on a horse, horse archery 5, 10 | 75.7, 84.3 | 75.5, 83.3 |
| crossbow; with strength 60; with proficiency 20 | 53.6, 53.9, 54.1 | 54.0 |

- **Levels of power draw count up to 4 above what the bow needs.** The two rows for bows show where it stops.
- **Rain counts fully as soon as it falls, snow not at all. Verified**: with a strength of 25 of 100 it does the same as with 100, for bows (0.90) and crossbows (0.74), and snow of 100 changes nothing (1.00).
- **Who shoots from horseback.** With horse archery 2 to 10 soldiers shoot with everything. **With 0 they only shoot with bows**, at 80% and about half as often, and neither throw nor use crossbows. **With 1 nobody shot at all**, not even with a bow. **Verified** with one soldier for each level and weapon, 0 in four scenes and 1 in three scenes of two modules. That 1 is worse than 0 is strange, and we have no explanation.
- Warhorn has these factors.

### 1.4. Awkward grips

Long weapons are weaker when the other hand holds a shield or the reins. Measured, against a one-handed weapon of the same damage, on foot or on the same horse:

| | with a shield | on horseback |
|---|---|---|
| one-handed weapon | 1.00 | 1 |
| two-handed weapon | 0.83 | 0.81 |
| two-handed weapon with the property "two hands" | not tried | 0.72 |
| polearm | 0.69 to 0.72 | 0.68 |
| polearm with the property "two hands" | not tried | 0.62 |

**The property "penalty with shield" (`0x8000000`) changes neither damage nor speed. Verified** for soldiers with 1200 blows: long weapons lose the same with a shield whether they have it or not (two-handed 0.80 and 0.81, polearms 0.71 and 0.74), and nothing without a shield. So the grip goes by the kind of weapon. What the property is for is **Unknown**.

**Law. Verified:** 0.85 for two-handed weapons and 0.72 for polearms, and with the property "two hands" 0.9 times that. With a shield it is at most 4% off. On horseback everything long was about 5% weaker than the law, because such weapons are also slower there. Riders with one-handed weapons do as much as people on foot: 113 points against 113. Warhorn has the law.

### 1.5. Limit

No blow or shot does more than 500. **Verified.**

## 2. What armor leaves

Armor works twice: it takes points away, and it weakens what is left by a part. Both times a random share of it counts, from 45% to all, drawn anew. The damage itself varies too, from 90% to all.

> left = (*q* · damage − *u* · *A* · *s*) · e^(−0.014 · *v* · *A* · *r*), but never below 0

*A* is the protection of the part of the body that is hit, *u* and *v* are the two shares, evenly from 0.45 to 1, *q* evenly from 0.9 to 1. *s* and *r* depend on the type of damage:

| Type | *s*: `armor_soak_factor_against_…` | *r*: `armor_reduction_factor_against_…` |
|---|---|---|
| cut | 0.8 | 1.0 |
| pierce | 0.65 | 0.5 |
| blunt | 0.5 | 0.75 |

For weapons with the property "extra penetration", `0x100000000000` among the flags of the item, both are multiplied by `extra_penetration_factor_…` (1 in Native). **Verified** with 0.5 in a changed module: blows that armor of 50 cut to 58 kept 85 with this property.

By place, after armor:

| Part | Blows | Missiles | Hits in the logs |
|---|---|---|---|
| head | × 1.2 | × 2.1 | 57 and 69: 1.19 and 2.11 |
| thighs, calves, feet | × 0.9 | × 0.9 | 150 thighs: 0.90, 3 calves: 0.91; blows: 46 thighs at 0.9 |
| everything else | × 1 | × 1 | within 0.5% of each other |

**Verified.** Warhorn has the same factors. Horses have an armor of their own, that of the item; blows at the head of a horse did 1.2 times as much as others (31 against 803 hits, in two modules).

**Verified on 2026-12-23** for cut damage with 2620 hits of known damage (20, 40 and 80) in `docs/measurements/blows-1.174.log` against four armors. The range from 0.45 describes means, spread and extremes:

| Lower end of *u* and *v* | Error of the means (χ², 11 cases) | Error of the spread |
|---|---|---|
| 0.40 | 35 | 35 |
| **0.45** | **26** | **41** |
| 0.50 | 361 | 988 |
| 0.55 | 531 | 279 |

At 0.45 every mean is within 0.5 points: for example 80 against plate armor gives 25.4 measured and 24.9 calculated; with 0.50 it would be 23.7. Warhorn uses 0.45.

**A shield on the back** protects like more armor, by its resistance and about 10. **Verified** with arrows of 85 and a shield of 40: the first arrow at each of 8 people did 46 to 59 damage, on average 51, where the law gives 47; in rain 33 to 45 where it gives 41. The following arrows did full damage, probably because these people had taken the shield off the back by then; blows with a sword at such backs were never weakened. The first arrows all hit the trunk or the arms, so what the shield does for head and legs is **Unknown**. The event that reports damage to shields never came for one on the back, so nothing shows that it loses hit points.

### After that

- The event −28 can replace the damage with any number, without limit.
- Blunt weapons knock out; the others kill if they bring the health to 0. Surgery may save somebody, see [troops.md](troops.md#skills).
- Damage below `damage_interrupt_attack_threshold` (3) does not break off a blow of the victim.

## 3. Blocks and shields

- A shield loses hit points: (damage − resistance) × (1 − 0.08 × shield skill), without the fraction. **Verified**: with resistance 0 or 40 and skill 0, 3 or 6 all eight shields of 2500 hit points that broke did so at exactly the blow that this gives, between the 20th and the 55th.
- Weapons with a bonus against shields (flag `0x4000000`) do twice the damage to them. **Verified**: 257 instead of 128.
- The event −80 is told the damage before resistance and skill, but with this bonus. **Its answer takes the place of that damage, so resistance and skill still count. Verified** with shields of 1000 hit points and an answer of 100: they broke at blow 10 without resistance and skill, at 17 with skill 5, at 17 with resistance 40 and at 28 with both. An answer of 0 protects the shield: 52 blows without a loss. Warhorn does the same.
- **The skill does not make a shield larger or faster**, although the guide says so. **Verified** for computer players: with skill 0, 5 and 10 a shield stopped arrows up to 38 cm to each side of the middle and none at 42 cm, and it is not raised faster either, see the next section. For the player: with skill 0 and 10 the shield stopped the same arrows, from 38 cm on one side to 34 cm on the other.
- A missile goes through a shield if its damage exceeds `shield_penetration_offset` (30) + `shield_penetration_factor` (3) × resistance. Only ammunition with that property. **Verified**: arrows of 89 went through shields with resistance 0, 10 and 15 (75) and never through those with 20 (90). What came through did about half of the damage, 34 to 52, whatever the resistance.
- **Crushing through a block** is possible with the property for it, on foot only with the overhead blow (**Verified**: from the left and the right 0 of 160). See below.

### A guard instead of a blow

**Verified** on 2026-12-25 with orders of scripts to soldiers, weapons for one and for two hands with a speed of 1, blows from the right that hit or went into the air. Times count from the order to let go; the blow takes 0.6 s.

| Order to block after | Ordinary weapon | Unbalanced (`0x800000000`) |
|---|---|---|
| 0.1, 0.2 s | the guard stands in the next frame, and the blow is gone | the same, but 0.067 s (4 frames) later |
| 0.25 s | the same | the blow goes on to its end |
| 0.3, 0.35, 0.4 s | the blow goes on to its end, then the guard stands in the next frame | the same |

So a blow can be broken off with a guard in its first half, and the delay of unbalanced weapons moves that limit forward. That the limit is half of the blow at other speeds too is a **Hypothesis**.

### Crushing through a block
**Verified** with 672 pairs who stood still, in two modules with a threshold of 2.4 and of 1.0. A blow can only crush if its damage before armor, the number that −80 is told, is above

> `crush_through_treshold` × 12 × *k* × (25.5 + weight of the shield or weapon that blocks) / (3.75 + weight of the striking weapon)

with weights in kg. *k* is 1 for cuts and 2/3 for piercing and blunt damage, and twice that for one-handed weapons. The numbers 12, 25.5 and 3.75 are a fit: damage was raised in steps of 15 to 30%, and all limits agree with the law within 3%. Other sums with nearly the same values would fit as well.

| Striking weapon, threshold 2.4 | Blocked by | No blow crushed at a damage of the item of | Most did from |
|---|---|---|---|
| two hands, cut, 2 kg | shield, 0.25 kg | 90 | 110 |
| 4 kg | the same | 64 | 75 |
| 6 kg | the same | 56 | 64 |
| 10 kg | the same | 38 | 44 |
| 15 kg | the same | 26 | 32 |
| 6 kg, blunt or piercing | the same | 38 | 44 |
| 6 kg, polearm | the same | 56 | 64 |
| 6 kg, one hand, blunt | the same | 75 | 90 |
| 6 kg | shield, 3 and 6 kg | 64 | 75 |
| 6 kg | shield, 10 kg | 75 | 90 |
| 6 kg | shield, 20 kg | 90 | 110 |
| 6 kg | sword, 1.5 kg | 56 | 64 |
| 6 kg | sword, 6 kg | 64 | 75 |

- **With a threshold of 1.0** the limits are 2.4 times lower.
- **Strength, power strike, proficiency and the speed of the weapon** help as far as they raise the damage.
- **The resistance of the shield does not count**: with 0, 20 and 50 the same blows crushed.
- **Above the limit**, however far, 83 to 85% of the blows go through a shield, and all of them through a weapon. So the guide is wrong in that weapons are crushed less often.
- **What comes through** is about half of the damage behind a shield and 0.7 of it behind a weapon, before armor.
- For a blow that crushes, −80 does not come.
- **On a horse that stands** the law is the same (**Verified**, 20 kinds of blows from above at people on foot). With 6 kg, blunt, one hand crushed nothing up to 75, 46 of 50 at 90 and all from 110; two hands nothing up to 38, 23 of 57 at 50 and all from 64. No blow above the limit was stopped, where on foot about one in six is.
- **Runners** who pass somebody follow the law too (**Verified**). −80 is told about 1.5 times the damage of the item for them, and that number counts: all 55 blows below the limit were stopped, and all 30 above it went through. So a run helps to crush.
- An earlier experiment does not fit: runners who ran straight at a shield crushed only 37 to 59% above the limit, and with the maul and the sledgehammer of Native none, although −80 was told up to 64. Why is **Unknown**.
- **At a gallop** it could not be measured. Blows from above reached only people whom the horse nearly touched, and in all 30 cases they did not hold their guard any more, although they were told to: the blow hit them as if they had no shield. That the law holds there with the higher damage is a **Hypothesis**.
- **Riders at riders:** a blow from above mostly hits the horse of somebody who blocks.
- In Native only the great hammer crushes shields when somebody with strength 10 stands still.
- Warhorn has this law (`crates/warhorn_mission/src/battle/blows.rs`), for riders as for people on foot.

## 4. Speed of weapons

At a speed of 1 the phases of an attack take

| Phase | Time |
|---|---|
| draw a melee weapon back | 0.35 s |
| strike | 0.6 s; 0.7 s on horseback; with one hand 0.62 s for a thrust and 0.61 s for a blow from the left. These are the times of `actions.txt` |
| draw a bow until the arrow flies | 1.5 s |
| draw the arm back to throw, then throw until the javelin flies | 0.6 s, then 0.23 s |
| raise a **loaded** crossbow until it can shoot | 0.3 s |
| each step of loading a crossbow | 1 s; **1.6 s on horseback** |

and all are divided by the speed. It is the speed rating of the item / 100, changed by three things:

- **Proficiency.** 100 changes nothing; every 100 points more or less make a weapon 7% faster or slower, a bow 11%.
- **Grip.** With a shield or on horseback a two-handed weapon or polearm has 0.15 less, or 0.20 less with the property "two hands". The proficiency does not help against that: it counts for the rating before the loss, as the row with a shield and a proficiency of 450 shows.
- **Option for the speed of combat**, melee only: 3% for each step away from the middle, setting 2. Soldiers and the player differ here. For soldiers all settings from 0 to 4 count. **For the player only settings above 2 count.** Setting 1 was not measured for the player. The grip counts first: the option multiplies what it leaves. A polearm of 60 with a shield takes 1416 ms at setting 0 and 1249 at 4, where this order gives 1418 and 1258 and the other one 1449 and 1235.

**Verified**, in milliseconds, draw back and strike. The original counts whole frames of 17 ms:

| | original | law |
|---|---|---|
| proficiency 20 | 383, 633 | 371, 636 |
| proficiency 200 | 333, 566 | 327, 561 |
| proficiency 450 | 283, 483 | 281, 482 |
| speed rating 70 | 500, 850 | 500, 857 |
| speed rating 130 | 267, 466 | 269, 462 |
| polearm or two-handed weapon with a shield | 416, 700 | 412, 706 |
| polearm with the property "two hands" on a horse | 433, 866 | 438, 875 |
| polearm of speed 60 with a shield | 783, 1333 | 778, 1333 |
| polearm with a shield, proficiency 450 | 317, 550 | 320, 548 |
| bow drawn with proficiency 20, 450 | 1633, 1083 | 1645, 1083 |
| crossbow, one step, with proficiency 20, 450 | 1049, 800 | 1059, 803 |
| crossbow, one step on horseback, proficiency 450 | 1283 | 1285 |
| crossbow raised with proficiency 20, 100, 450 | 333, 300, 250 | 318, 300, 241 |
| javelin with proficiency 20, 450: arm back, throw | 633, 250; 483, 183 | 636, 244; 482, 185 |
| combat speed 0, 1, 3, 4, strike of soldiers | 633, 616, 583, 566 | 638, 619, 583, 566 |
| combat speed 0, 2, 3, 4, thrust of the player | 616, 617, 600, 583 | 620, 620, 602, 585 |

**Shields.** Neither the speed rating nor the shield skill counts. **Verified**: with ratings of 60, 100 and 150 and skill 0, 5 and 10 the hand of computer players rose alike in every frame. That of the player did too, with ratings of 60 and 150 and skill 0 and 10.

Which actions the speed applies to is said by a flag of the action ([animations.md](animations.md)).

## 5. Missiles

**A missile starts 1.2 times as fast as its weapon says, in m/s.** Whatever helps or hinders the shooter counts for the energy, so the speed grows only with its square root:

| | bow | thrown | crossbow | pistol |
|---|---|---|---|---|
| energy, its skill, per level | power draw +12%, up to 4 levels above what the bow needs | power throw +10% | | |
| energy, on horseback | 80%, and 1.9 points more per level of horse archery | the same | | not tried |
| energy, in rain | 90% | | 75% | |

**Verified.** 62 kinds of shooters agree within 1.5% (after what is lost on the way), and those with bows within 0.4%:

| Weapon of 60, unless something else is said | original | law |
|---|---|---|
| bow, power draw 0, 2, 4, 6, 10 | 72.0, 80.3, 87.4, 87.4, 87.4 | 72.0, 80.2, 87.6, 87.6, 87.6 |
| bow that needs power draw 3, archer with 5, 7, 10 | 90.9, 97.7, 97.7 | 91.1, 97.7, 97.7 |
| bow on a horse, horse archery 5, 10 | 68.1, 71.7 | 68.1, 71.6 |
| bow of 220 | 265 | 264 |
| javelin of 30, power throw 0, 5, 10 | 36.2, 44.4, 51.2 | 36.0, 44.1, 50.9 |
| crossbow | 71.1 | 72.0 |

- Strength and proficiency do not count for the speed.
- A war bow (59) in the hands of someone with power draw 4 shoots at 86 m/s, a crossbow (66) at 79. Warhorn has the law.
- Missiles that a script creates with `add_missile` do not get the 1.2. **Verified** with 30 and 60.
- There is no limit at 255 m/s, as the bow of 220 shows.
- **Drag** grows with the square of the speed: deceleration = `air_friction_arrow` × speed² (0.002), or `air_friction_bullet` for guns. Warhorn uses the first one.
- Accuracy: proficiency, accuracy of the weapon and its **damage** decide the size of the crosshair, and moving makes it wider. The formula is **Unknown**.

## 6. Speed of people

**Verified.** *W* is a weight in kilograms: all that is worn, and the drawn weapon once more for every 0.4 m of its length. The best speed on foot is 3.0 m/s, multiplied by

> 0.9 + (0.49 × agility + 2.1 × athletics + 17.5) / (W + 70)

With `can_run_faster_with_skills = 1`, as in Diplomacy:

> 0.9 + (0.3 × agility + 1.8 × athletics + 7.5) / (W + 30)

The acceleration in m/s², where *W* is without the drawn weapon, is

> 350 / (W + 70) × (1 + (6.67 × athletics + 2.67 × agility + 5.33) / (W + 40))

| Best speed, m/s | nothing | agility 15 | agility 30 | athletics 5 | athletics 10 | 20 kg | 40 kg | 60 kg | club of 10 kg and 1 m, in the hand |
|---|---|---|---|---|---|---|---|---|---|
| usual, original and law | 3.513 | 3.765 | 4.080 | 3.963 | 4.413 | 3.332 | 3.217 | 3.138 | 3.242 |
| with the key, original and law | 3.540 | 3.900 | 4.350 | 4.440 | 5.340 | 3.204 | 3.060 | 2.980 | 3.088 |

"Nothing" is agility 3 and athletics 0. Both laws for the speed agree with the original in all digits that we can read, for 14 kinds of people with 0 to 60 kg, agility 3 to 30, athletics 0 to 10 and clubs in the hand. The acceleration agrees within 2.5%.

- **They stop as fast as they start. Verified** with athletics 0, 5 and 10: the speed falls by the same 6.7, 10.8 and 15 m/s² to nothing.
- **They start slower.** The measured people were soldiers whom a script sent to a place on flat ground. At first they got only 2.5 instead of 3.0 m/s, times the same factor. 1.9 to 3.1 s after the order this began to rise evenly, by 0.58 m/s², until the 3.0 were reached. Two of three also fell back to 2.5 for a second before. When exactly it begins, and whether it holds for the player or for people who fight, is **Unknown**.
- Strength does not count, and what is worn counts wherever it is worn.
- Two examples with the first law: a recruit with 10 kg, agility 7 and athletics 1 gets 1.19; a knight with 45 kg, agility 12 and athletics 4 gets 1.18. So the original hardly slows down a knight, because his skill makes up for the armor. Warhorn has both laws.

Horses: speed and maneuver of the item, riding skill. The formula is **Unknown**.

## 7. Hits

- A weapon is a capsule that hangs on the bone of the right hand item (19) and moves with the animation, as long as the length of the item, whatever its mesh looks like. Bodies are spheres on their bones. A blow lands when they touch, so the animation decides reach and timing, and a changed animation changes the fight.
- A blow **bounces** if it is too slow, comes at an odd angle, does too little damage or hits with the shaft. Short weapons are treated more kindly, polearms less. How the shaft is found is **Unknown**.
- **Kicks** have a [section of their own](#71-kicks).
- **Horses rear** in front of a polearm that pierces, is at least 1.3 m long and meets them faster than `lance_pike_effect_speed` (3).
- **Couched lances** hit without an order when the horse is fast enough: from 6.5 m/s on they did, at 5.9 m/s and below never. Before armor and the place that is hit,

  > damage = (damage of the weapon + 2) × `couched_lance_damage_multiplier` × (speed in m/s / 3)²

  times the factors of [section 1.3](#13-skill-strength-horse-and-rain) and the random part of section 2. **Verified** with 112 hits, lances of 10 to 60 damage, 6.5 to 10 m/s and a multiplier of 0.65 and 1.3: 2% off in the middle, single groups up to 10%, the light lances at most. So a lance of 26 does about 177 at 9.6 m/s.
  - Power strike and proficiency count (10 levels: 1.86, 450 points: 1.53). Strength (60 instead of 10), the weight (6 kg instead of 2) and the speed rating of the lance (60 instead of 100) do not, and neither do the loss by the grip and `melee_damage_speed_power`.
  - The limit of 500 comes before the random part: lances that would do more did 451 to 499.
  - The victims stood still. That the closing speed counts and not that of the horse is a **Hypothesis**, by the rule for other blows.
- **Charging horses:** charge of the horse × `horse_charge_damage_multiplier`, blunt; every person who is hit costs speed, less for a higher charge.
- **Falls:** `fall_damage_multiplier`. The formula is **Unknown**; the time in the air probably counts.
- Riderless horses stay unless `horses_try_running_away` is set.

### 7.1. Kicks

**Verified** on 2026-12-25: the player on foot, standing, kicked soldiers who were held in place until just before it landed (61 hits; `hands-1.174.log`).

- E starts `kick_right_leg` at once, without one of the `prepare_kick` actions. It takes 0.7 s, and it lands 0.35 s after its beginning. One victim who came near later was hit after 0.45 s.
- It reaches victims whose place is up to 1 m from that of the kicker, measured before it: hits at 40 to 100 cm, none at 104, 109 and 120. At 70 cm it hits 15 degrees to the left and to the right and 30 to the right, but not 30 to the left, nor 45, 60 or 90 to either side. It is the right leg.
- **Damage** goes to the hips (bone 0) and grows with strength only. Whether it is blunt is **Unknown**:

  | Strength | 3 | 10 | 20 | 30 | 40 | 60 |
  |---|---|---|---|---|---|---|
  | damage without armor | 4 | 6 | 9 | 12–13 | 15–17 | 23 |

  3 + strength / 3 is never more than 2 off. Power strike 10 with proficiency 450, and athletics 10 with agility 30 change nothing: 6. The weapon in the hand does not count either; the item of the hit is −1.
- **Armor:** with strength 40 it leaves 12–14 of armor 5, 10–13 of 10, 6–9 of 20, and with strength 10 nothing of 50. The victim reels even then.
- **No guard helps.** Those who blocked with a sword or a shield took the full damage and reeled. A blow held ready was lost.
- The victim plays `strike3_abdomen_front` for 0.85 s, can do nothing, and is pushed away about 1.5 to 2 m during the first 0.7 s (from 0.7 m to 2.2 m, from 0.8 m to 2.7 m).
- **Soldiers did not kick** in 60 s of fights at close quarters: 80 of them, on foot, in a mission of our tests without flags. That they never do is a **Hypothesis**.
- A script that starts a kick by its animation only shows it: 18 variants hit nobody. A `prepare_kick` action goes on to the next number every 0.05 s until it is `kick_right_leg`.

Whether a kick meets friends and horses, and how it goes while walking, is **Unknown**.

## 8. Computer players
Hardly anything is known, and the guide confirms our view that modules can only steer them. Three facts:

- With `ai_decide_direction_according_to_damage` they prefer the direction that does more damage.
- They do not use a crossbow or gun without ammunition.
- They treat weapons that only work on horseback as usable on foot too.

**Weapons with a second form** (javelins with a spear). **Verified** on 2026-12-25 with 44 soldiers on foot and an enemy who walks towards them:

- With the enemy within 3 m when they choose, they take the spear at once: 21 of 21 at 0.7 to 2.9 m. From 6.9 m on they threw, 20 of 21; one with a single javelin took the spear at 7.7 m, and one at 4.7 m. Nothing was measured in between.
- They went from throwing to the spear when the enemy was near: it was first seen in the hand at 0.7 to 2 m, 11 times, and some still held a javelin at 2.4 to 3.2 m. Nobody went back to throwing, but the enemies stayed near.
- With the last javelin the spear is gone too, and the hand is empty.
- The slot keeps the item of the first form. The item in the hand is that of the form in use. X changes the form of the player and back, also with a shield on the arm.
