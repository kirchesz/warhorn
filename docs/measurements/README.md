# Measurements in the original

Answers of Warband 1.174 to our experiments. Modules that we make from Native with `script reference <folder>` run them and write to `rgl_log.txt`; only our own lines are kept here. `script compare <log>` prints what they mean, except for the logs of `--riders`, `--outfits`, `--events`, `--looks`, `--rest` and `--hands`, which it does not know. What we learned from them is in [docs/specs](../specs/README.md).

| Log | Made with | About |
|---|---|---|
| `warband-1.174.log` | no option | `WHTEST`: operations of scripts; `WHSPEED`: speed of parties |
| `blows-1.174.log` | `--blows` | `WHBLOW`: damage of cuts by armor; `WHARMOR`: what the victims wear |
| `classes-1.174.log` | `--classes` | `WHCLASS`: infantry, archers and cavalry |
| `formulas-1.174.log` | `--formulas` | damage, times, missiles, running, shields, equipment and faces of soldiers |
| `formulas-changed-1.174.log` | `--formulas`, module `WarhornTest2` | the same with other settings in `module.ini` |
| `formulas-more-1.174.log` | `--formulas`, earlier versions | who comes at an entry, experience, practice |
| `player-1.174.log` | `--player` | the same for the player |
| `speed-1.174.log` | `--player`, all its modules | blows at every distance; each line `POWER` begins the part of a module and gives its `melee_damage_speed_power` |
| `riders-1.174.log` | `--riders`, both modules | blows of riders and at riders, moments of a strike, weather, what was left open. Five runs one after another, each with its own `POWER` and its own numbers of experiments; `COUCHED 1.3` marks the run with another `couched_lance_damage_multiplier` (0.65 in the others). Lines of people who stood after a stop were left out |
| `outfits-1.174.log` | `--outfits` | what soldiers take when they own more pieces of a kind, or get them from a script |
| `events-1.174.log` | `--events` | the order of events, props, answers of −42 and −80, large bags, armor with modifiers, limits of riders, health of heroes, how often scripts are asked |
| `looks-1.174.log` | `--looks`, both modules | more bags, hit points of props in scenes of Native, buttons of the mouse, crushing through blocks. Four runs one after another; each begins with a line `THRESHOLD`, its `crush_through_treshold`, and has its own numbers of experiments. How things are carried and the bar of a prop were seen on pictures, which are not kept |
| `rest-1.174.log` | `--rest` | what was left open after that: how far riders turn with blows, blocks and lances, crushing on horseback and at a run, what −28 is told, bolts in large bags. Five runs of module versions one after another; each begins with a line `RUN` and has its own numbers of experiments. In the gallops of the runs 1 to 3 it is not written down whether the victims held their guard, and they did not, so only those of the runs 4 and 5 are of use. The four ways to carry, backs and the distance of the bar were seen on pictures |
| `hands-1.174.log` | `--hands` | things on the ground, kicks, blocks after a blow, javelins with a second form. Eight runs of module versions one after another; each begins with a line `RUN` and has its own numbers of experiments. 1: everything, but the victims of kicks walked about, so only its hits are of use, and F was pressed without looking at the ground. 2: victims held in place. 3: how far F reaches; its experiments 2 to 4 failed. 4: the player before somebody who falls. 5: the fallen in a mission with the flags of a battle. **1, 4 and 5 say nothing about what the fallen leave**: record 32 does not see it, and the player looked elsewhere. 6: people who fall in missions that differ in one thing, with a list of all that lies there. 7: the player takes the sword of a fallen; then again soldiers near things and near a friend who dies; then one of the old experiments with the list (the sword lies 2.9 m from the player); the last mission broke off after half a second. 8: the player takes the shield of a fallen. The version in the repository makes all of it in one run. Whether a name and "Equip" are shown, and what lies beside the fallen, was seen on pictures, which are not kept |

## Lines that begin with WHFORM

`KIND <number> <name>` gives an experiment its name, and the names say what is special about it. Numbers belong to the log in which they are, and after a line `POWER` to its part.

Unless the name says something else, a weapon does 100 with a speed rating of 100 and a length of 1 m, everybody has strength 10 and proficiency 100, no skills and no armor. Weapons **for shots do 60, and shooters have a proficiency of 450**. The damage in the log is what the victim would lose, after everything.

After the word `WHFORM` come the number of the record and then its fields. Times are milliseconds and exact to a frame of 17 ms. Speeds are measured along the direction in which somebody looks.

| Record | Fields |
|---|---|
| 1, a hit | experiment, bone, item, damage, *since*, *held*, speed of the striker and of the victim in cm/s, distance of the two in cm, victim |
| 2, an action ends | experiment, the action, the one that follows, how long it took |
| 4, a missile lands | experiment, what it hit, time in the air, distance in cm |
| 5, somebody runs | experiment, time, speed in mm/s, way in mm, who |
| 6, equipment | experiment, the items in the places 0 to 5: weapons, helmet and armor, −1 if empty. In experiments whose name begins with "holds" the items in the right and the left hand, then zeros |
| 8, practice | soldier, points of proficiency spent before, proficiency |
| 9, experience | experiment, level of the victim, experience gained |
| 10, a soldier | soldier, four attributes, six words of skills with four bits for each skill, the first in the lowest |
| 11, a party | experiment, hours since the start, hour of the day, x, y, morale |
| 12, a shield rises | experiment, time since the order, height of the left hand in mm, who |
| 13, a shield is hit | experiment, damage before resistance and skill, how far to the side the missile started in cm |
| 14, a trigger runs | experiment, time since the mission began |
| 15, the player | experiment, option for the speed of combat, proficiency, strength, power strike, power draw, shield, athletics |
| 16, somebody stands before a camera | experiment, distance in cm |
| 17, a hit by or at somebody who moves | experiment, bone, damage, *since*, *held*, speed of the striker and of the victim in cm/s (of the horse, if there is one), how much further the striker is turned than the victim, in degrees, where the victim is as seen from the striker: to the right and ahead in cm, item |

| 18, an event | its number, time, its first four parameters. −7 and −100000 mean none. 0 is a trigger of every frame; 1 and 2 are remarks: an agent and its horse. For events of presentations the overlay and the number that comes with it |
| 19, a rider | 1 for a shot and 2 for a hit, experiment, then angles in degrees with the left positive: where the victim is, the weapon, the look, the horse |
| 20, a missile of a rider lands | experiment, where the victim is in degrees, where the missile landed from the rider in cm: x, y |
| 21, a prop | the event, experiment, both parameters, hit points, time, `pos1` in cm: x, y, z, x of `pos2`. 0 is a remark: experiment and who strikes. −1: prop in a scene, its hit points and their maximum |
| 22, a variation | kind of prop, x, y, both numbers |
| 23, ammunition | experiment, all shots, those of the places 0 to 3 |
| 24, health | troop, health that was set in percent, in points, in percent as read back, skill of the party |
| 25, calls | hour, calls about skills for the player and for others; calls about sight where the player looks, is looked at, and neither; the greatest distance of these three |
| 26, a pose of a rider | 100 times the experiment and a bone, angle of the look in degrees with the left positive, action, then as seen from above and from the horse in cm: place of the bone, and the points 1 m along its axes x, y and z, each with x and y |
| 27, what −28 is told | which of the two triggers, experiment of the victim, damage, `reg0`, whether a horse, a person or the victim did it (0, 1, 2), parameters 4 and 5. Fields after that mean nothing |
| 28, a loss | experiment, health lost in whole points; often one more than the damage, as health is not whole |
| 29, before a prop with a bar | distance in cm, 0 for a prop with triggers and 1 for one without |
| 30, a guard | written before the record 17 of the same hit: experiment of the striker, whether the block stopped it, what the victim does to block (0 nothing), the item in their left hand, where they see the striker: to the right and ahead in cm |
| 31, an item event | −53 or −54, item, time, three parameters, experiment. It never came |
| 32, a thing lies there | experiment, item, how many, time, then the place of the first from the middle of the experiment in cm: x, y, z |
| 33, a movement | experiment, 0 for the one who is watched and 1 for the enemy, animation of the body and of the upper body, time since the order, distance in cm |
| 34, a hit near a kick | experiment, step, item (−1 for a kick, but also for a fist), damage, bone, time since the kick began, distance in cm, what the victim does to block, victim, striker. In the experiments in which a script asks for a kick, all are fists |
| 35, after a kick | experiment, step, time since it began, distance in cm, speed of the victim in cm/s along its look, animations of the player (body, upper body) and of the victim |
| 36, belongings | experiment, step, time, items in the four places, in the right hand, in the left hand; written when something changes |
| 37, something is offered | experiment, step, angle in degrees with the left positive, distance in cm, item, time |
| 38, which form | experiment, time, distance of the enemy in cm, item in the hand, shots left |
| 39, a guard after a blow | experiment, time since the order to let go, attack action, defend action, animation of the upper body |
| 40, somebody falls | experiment, time, 1 if only stunned, items in the right and in the left hand |
| 41, a thing lies there | sort (7 placed by a script, 9 left by the fallen), item, its number, time, then its place in cm from the first of the fallen (from the zero point of the scene among the soldiers near things): x, y, z |

The steps of the first experiment with kicks in run 2: distances 40, 50, 60, 70, 80, 85, 90, 95, 100, 105, 110, 120 and 130 cm straight ahead, then at 70 cm the angles 15, −15, 30, −30, 45, −45, 60, −60, 90 and −90, then twice each a guard with a sword, a guard with a shield and a blow held ready. In all others the victim stands at 70 cm. In `blocks 4800`, `5100` and `5200` a script gave the attack action −2, 0.2 s before and 0.1 and 0.2 s after the order to let go: it does not break a blow off, and before the order it lets go.

In record 1 the experiments "hammer" are blows that **went through a block**. Those that were stopped by a shield are in record 13. Blows that a sword stopped are in none of them.

**Clocks of blows.** *Held* runs from the order to draw the weapon back to the order to let go, so the time to draw it back is part of it: 0.35 s at a speed of 1. *Since* runs from the order to let go to the hit.

**Clocks of shots.** Nobody gives orders to shooters. *Held* is how long the action 1 lasted, drawing back included, and *since* runs from the beginning of the action 2 to the hit, so the flight is part of it. For javelins this works. **Bows, crossbows and guns never show the action 2**, so both numbers mean nothing for them; the time from the shot to the hit is in record 4.

**Actions:** 0 nothing, 1 draws back or aims, 2 strikes or throws, 3 after a hit, 4 was blocked, 5 loads, 6 after a throw, 7 breaks off.

**Bones:** 0 hips, 1 to 3 left leg from the thigh down, 4 to 6 right leg, 7 belly, 8 chest, 9 head, 10 to 14 left arm from the shoulder down with the shield last, 15 to 19 right arm with the weapon last. In record 17 a hit at a horse has 100 more. Horses have a skeleton of their own; their bone 7 is the head.
