# What this changes for Warhorn

The comparison of this specification with our measurements and our code, made on 2026-12-23. What the engine has taken over since then is in [section 3](#done). Who may write what is said in [clean-room.md](../clean-room.md). [How to read the marks](README.md#how-sure-we-are).

## 1. Confirmed

Independent sources agree, so these can be relied on.

| What | How it was confirmed |
|---|---|
| Damage: strength / 5, 0.85 + 0.0015 × proficiency, power draw 14%, 0.014 per point of armor, head 1.2 and 2.1 | measured by us before we read anything about it |
| The rest of the damage: power strike 8%, power throw 10%, the time a blow is held, awkward grips, rain, horse archery, the way through the air | measured with `script reference --formulas`, [combat.md](combat.md#1-damage-of-a-blow-or-shot) |
| Speed of missiles, weapons and people | the same, [combat.md](combat.md#4-speed-of-weapons) |
| Shields: what they lose, bonus of axes, arrows that go through, shields on the back | the same, [combat.md](combat.md#3-blocks-and-shields) |
| Load, spare horses, morale, script and ships on the map; the skills behind the pace | the same, [world-map.md](world-map.md#2-speed) |
| Equipment of soldiers, the seed, faces of modules with two skins | the same, [troops.md](troops.md#4-what-a-soldier-takes-into-battle) |
| Growth of proficiencies by points, experience for a kill | the same, exact to the last digit |
| Times of triggers | the same, [triggers-and-callbacks.md](triggers-and-callbacks.md#times) |
| Armor counts for **45 to 100%** | a fit of 2620 measured hits, see [combat.md](combat.md#2-what-armor-leaves) |
| Speed of parties: logarithm of the size + 16, prisoners half, riders +20%, all riders +25%, path-finding 3%, forest 0.7, night 0.6 | measured by us; 20% and 25% are the pace of the two troops that were measured |
| Health 35 + strength + 2 × ironflesh | measured by us |
| Experience for a defeated enemy (level + 10)² / 10, multipliers of `module.ini` | our code had the same |
| Levels 33, 51 and 60 | measured by us |
| Personality of parties | all values in both modules fit |
| Priorities of actions | all 670 actions fit |
| Time of the frames in armors, bows, quivers and heads | counted in all item meshes |

## 2. Open questions of the plan that have an answer now

| Question | Answer | Mark |
|---|---|---|
| Why the lone player was 7% slower | a low riding skill: riding 1 gives 8%, [rule](world-map.md#2-speed). Goods come on top | Verified |
| Why knights had path-finding that is not in the files | missing skill points are given out when a campaign begins, the same in every campaign | Verified |
| Experience for the levels 52 to 59 | [table](troops.md#levels) | Source |
| What personality means | [table](world-map.md#personality) | Verified |
| When triggers run for the first time | in missions at a random moment of the first interval | Verified |
| At which distance simpler meshes are shown | [law](scenes-and-missions.md#7-level-of-detail) | Verified |
| Which frames of a mesh are what | [table](resources.md#3-vertex-animation) | times Verified |

## 3. Where Warhorn differs

Ordered by how much a player would notice, within three groups by what has to be done first. "Rule" links the description.

### Done

Written on 2026-12-23 by a session that had only read this specification and the measurements. Tests in `crates/warhorn_mission/src/battle/laws.rs` let the engine itself repeat the experiments and compare the results with `formulas-1.174.log`, `formulas-changed-1.174.log`, `formulas-more-1.174.log`, `player-1.174.log` and `speed-1.174.log`. `gauge [number]` in the console shows the values for a fighter.

| What | How exact the engine is |
|---|---|
| Flags of weapons: bonus against shields, penalty with shield, not on horseback | as in the files of Native. What the penalty with shield does is not described, so it does nothing |
| Speed of missiles | 1.5% at most |
| Damage of missiles: power draw with its limit, power throw, horse archery, rain, what is lost on the way | 4.5% at most, 1.2% on average |
| Damage of blows: power strike, proficiency, strength, how long it was held, awkward grips, from above | 5% at most, on a horse 8% (long weapons against one-handed ones) |
| Damage along a strike, with the power limited to 1 to 2 | 3% on average over more than 100 moments |
| Speed of weapons with proficiency, grip and the option for the speed of combat | one frame |
| Speed and acceleration of people, with both settings of `can_run_faster_with_skills` | 1.5 mm/s, and 3% |
| Shields: what they lose, bonus of axes, arrows that go through, shields on the back | the same blow breaks them; arrows 8%, shields on the back 10% |
| Lower end of armor, limit of 500 | means within 0.7 points |
| Soldiers without horse archery do not shoot from a horse | |

What the description leaves open, and what the engine does there:

- Damage of a bow that is not fully drawn is an estimate.
- A shield on the back protects the body from missiles from behind, not head and legs.

The specification has since answered the other questions that this session had, see the next section.

### Measured after that

Measured on 2026-12-23 with `--riders` ([riders-1.174.log](../measurements/README.md)), and then written into the engine by the same session as the table above. The tests in `battle/laws.rs` repeat these experiments too.

| What | How exact the engine is |
|---|---|
| Moment of a strike in milliseconds, for all weapons, on foot and on a horse; swings at somebody to the side; what a second victim gets | 5% at most, on a horse 8% |
| Movement of the two fighters | the speed of a blow is at most 0.13 off in groups of 5 hits and more (at 9.6 m/s it is about 1.6), swings of runners 0.19 |
| Couched lances | 3% in the middle of all hits, single groups up to 10%, those of 4 hits and fewer up to 15% |
| Loaded crossbows, loading on horseback, the moment until a javelin flies | one frame |
| Soldiers with horse archery 0 shoot with bows only, those with 1 do not shoot | as described |
| Extra penetration | 6% |
| Soldiers whom a script sends somewhere start slower; people stop as fast as they start | 1 cm/s, and 3% |
| Fists | 0.3 points |

What the description leaves open, and what the engine does there:

- **Along which line the closing speed is measured.** The log shows that all of the speed of the horse counts, even if the victim is 70 degrees to the side. So the engine takes the speed along the way of the horse, and for people on foot along the direction in which they look.
- **Late thrusts at riders**, after 440 ms, are not compared. At a gallop they fell short of the law from 450 ms on; they are too few to give one of their own, so the engine follows the law.
- **A blow that reaches a rider before the horse** gives the rider all of it and the horse nothing, since in the original no rider was hit first by a blow that hit both. In the engine a blow from above mostly reaches a rider alone. A couched lance hits only whom it reaches first.
- Riders lose nothing at any angle to the side. That about 13 swings at victims behind a galloping horse did less is left out.
- Swings of people on foot do nothing to a victim more than 105 degrees to the side. This comes from four hits.
- Blows from above more than 350 ms after the order have full speed. The few in the logs had 0.9 to 0.97.
- Who strikes at somebody who moves away does less, down to nothing. This was a hypothesis; `blows-1.174.log`, where some strikers walk backward, fits better with it than without.
- Only soldiers whom a script sends somewhere start slower, for 2.5 seconds (the original took 1.9 to 3.1). Whether those who fight do is not known.
- That soldiers without horse archery shoot half as often is left out, because nobody knows why.
- A blow ends at the second victim. That a swing from the side also goes on from one person to another who only stands close, with half, is an estimate: only horse and rider were measured. So is that extra penetration of a bow or crossbow counts for its missiles.

### Rules of the campaign, measured

Written on 2026-12-23 by another session that had only read this specification and the measurements. The tests in `crates/warhorn_world/tests/measured.rs`, `crates/warhorn_render/src/detail.rs` and `crates/warhorn_script/tests/machine.rs` compare the engine with what was measured.

| What | How exact the engine is |
|---|---|
| Missing points of troops at the start of a campaign. `troop` in the console shows them | all 282 soldiers of Native that are no heroes have the sums of the original. Who gets which skill is a draw of our own: 937 skills are raised (original 939), 6.1% of them above a third of the attribute (7.7%) |
| Speed of parties: load, spare horses, morale, skills. `party` in the console shows the parts | 45 experiments of `formulas-1.174.log` within 0.33%, 13 parties of `warband-1.174.log` within 0.39% |
| Equipment of soldiers and of heroes, from what the troop owns now. `kit <troop>` in the console counts draws | drawn by the shares of the description. In 37 experiments of `outfits-1.174.log` with about 700 soldiers each at most 5.3 points off, except experiment 35, where a second sword was taken by 32% and the engine gives it to 44% |
| Distances of simpler meshes, with the window and the option "Character Detail". `detail` in the console shows them | within half a meter of every change that was seen |
| Full triggers: interval and rearm are added, events rearm, missions begin at random moments | the six experiments come as often as in the original, within 0.05 s |

What the description leaves open, and what the engine does there:

- **Ships** are left out. `game_get_party_speed_multiplier` came later, see [below](#events-numbers-and-looks).
- **Kinds of equipment are drawn on their own.** In the original they are linked: of 663 soldiers with two hats and two coats, none guaranteed, 2 wore neither, in the engine about one in six.
- **Guns first, then the other ranged weapons by their own shares.** With a bow, a crossbow, a pistol and a sword 15% take the crossbow (original 19%). Of a bow and javelins of one price the bow is first with 87% (95%).
- **More than six pieces of one kind:** only the six dearest are worn, and on top of a sword or quiver count only the five dearest. Bolts come on top like arrows.
- **Thrown weapons on top:** a second bundle with 27% if two are owned and 22% if more, any of the others alike. Beside a bow or crossbow each one that is not dearer with 35%.
- **The player and the companions** wear what is in their equipment; what the original does there is not known. Merchants are dressed out of their record.
- **Weapons without the property "primary"** are held like others. All weapons of soldiers in Native have it.
- **A better mesh comes back** only 5% nearer than where it was left, so that nothing flickers. The option is at half until the player changes it. A level that is missing takes the next one (a hypothesis of the description).
- **On the map** triggers run first after one interval, and in missions every moment of the first interval is equally likely.
- **Saved games** of before load as they are. Their troops get no points, their parties keep their morale, and triggers keep the moments that were stored; the new sum counts from their next run.

### Events, numbers and looks

Written on 2026-12-24 by a session that had only read this specification, the measurements and the files of the game. It was the table "Can be done now". The tests of each part run without the game. Those with the game check both modules.

| What | How exact the engine is |
|---|---|
| Events of missions −20, −24, −56, −58 | −20 at 0.2 s, −24 with the window of a battle. −56 also when the horse falls |
| Props that are hit and destroyed (−42, −43), with hit points and their bar | the place of the hit is in `pos1` and the agent in x of `pos2`, as the scripts of Native read them. `strike <prop> [damage]` in the console |
| Siege ladders that are pushed (−45, −46) | run on the way and at the end. `props` in the console lists them |
| Events of items −51, −52, −80 | numbers of what was hit as in [the list](triggers-and-callbacks.md#items) |
| Mouse over overlays (−63, −64), with the box about an item | the box shows what the description of an item shows |
| Banners on the map (−70) | the icons of the custom banners of both modules run |
| Modifiers of items: damage, armor, shields, horses, ammunition, large bags | the numbers of [items.md](items.md#5-modifiers), which are **Source**. The item window shows them. `give <item> [count] [modifier]` and `agent` in the console |
| Books of reference | `game_get_skill_modifier_for_troop` is asked for the player and companions each hour and when a window opens or closes. `party` in the console |
| `game_get_party_speed_multiplier`, `game_check_party_sees_party` | as the description says; asked when the speed is worked out again and before somebody reacts to a party |
| `hero_xp_multiplier`, `player_wounded_treshold`, `hero_wounded_treshold`, experience in the arena | a tenth in missions with teams of the arena kind |
| Experience for the levels 52 to 63 | the table, rounded to 32-bit floats |
| Women in armor | the frame with time 10 |
| Bowstrings, quivers, scabbards, carried shields | the [frames](resources.md#3-vertex-animation): the string goes with the draw, the quiver empties, the scabbard is empty while its weapon is in the hand, the shield lies on the back unless it is on the arm |
| Particles | alpha starts from 0 |
| Arrows in the ground and in things | gone after `mission_object_prune_time` |
| Overhead blows from horseback with one hand | allowed |
| A hit on an agent (−28): blows, missiles, couched lances, charges, falls with a horse and what scripts deal | asked before the damage is taken; the answer replaces it, without a limit. `battle` in the console counts the hits and shows the last one that was changed |
| Shape for women | the skins whose flags are 1 |

A fault of the engine came to light on the way: **the charge of a horse did no damage in battles**, because it was read from the wrong number of the item. Now it does, so battles with cavalry end differently than before.

What the description leaves open or what was left out, and what the engine does there:

- **−55** comes since fighters can mount during a battle, see [below](#mounting-scenes-and-things-that-appear).
- **The variation numbers** of scripts are the two numbers of a scene object, and **the number with −45** is the time that is left, in hundredths of a second. Both were measured later and are right.
- **The third number of `show_item_details`** is the price in percent of the value, as measured later; 0 shows none, where the original says that the item is free.
- **Armor modifiers** leave a part with 0 at 0, as in the original.
- **Arrows** go after the prune time, as the [description](items.md#8-things-on-the-ground) says since then. Weapons and shields are dropped since the branch `feat-weapons-in-hand`, see [below](#weapons-in-hand-things-on-the-ground-and-kicks).
- **−28** is told: in `reg0` the weapon in the hand, the bow for an arrow, the javelin, -1 for fists, a charge and a fall, and for damage of a script the item that it names; as parameter 5 the arrows, bolts or javelin, else -1; as the attacker of a charge the horse, as the shield bash of Diplomacy expects it. Parameter 4, the bone, is an estimate: the engine knows only head, body and legs and tells 9, 8 and 1 (the head of a horse is 7), and 0 for damage of a script and for a fall. Of several triggers that answer, the last counts, and each is told the damage as the engine has it, as [measured later](triggers-and-callbacks.md#what-28-is-told). Hit points that a script gives meanwhile count before the damage is taken, at least 1 and at most the full; Diplomacy adds the extra damage of spears against horses this way. An answer that is the damage it was told changes nothing. −28 comes before −26, −52 and −80 of the same hit.

### Crushing, riders, props and places to carry

Written on 2026-12-24 by the same session, after these were measured with `--events` and `--looks`; the limits of riders for blows, the bar's distance and crushing from horseback after `--rest`. The tests in `battle/laws.rs` repeat the experiments of crushing and of riders.

| What | How exact the engine is |
|---|---|
| Crushing through blocks, by the [law](combat.md#crushing-through-a-block) | 578 of 584 steps of `looks-1.174.log` come out as there; the six others stand next to a limit. From horseback every blow above the limit goes through, the 40 steps of `rest-1.174.log` come out as there; at a gallop this is an estimate. `gauge` in the console shows the limits |
| Shots of riders beyond the [limits](animations.md#how-far-riders-turn) | bows 180° to the left and 29° to the right, crossbows 130° and 86°, thrown weapons 160° and 74°; the missile goes along the nearer limit. 184 of 202 landings of `events-1.174.log` within 15°. `gauge` |
| Riders' [limits](animations.md#how-far-riders-turn) for blows, blocks and couched lances | thrust 138° to the left and 86° to the right, swings, overhead and blocks 115°, couched lance 43° and 37°; beyond that the nearer limit, and nothing is refused. The chest makes two thirds of the turn. 2407 of 2505 poses of `rest-1.174.log` within 15°; the others are where the arm changes sides behind the back. `gauge` |
| Where [sheathed items](items.md#where-sheathed-items-sit) sit | by the table |
| −80 | the answer takes the place of the damage, before resistance and skill |
| [Destructible props](scenes-and-missions.md#destroying) | 100 hit points where the file names none, the answer of −42 replaces the damage, props without the flag are told 0 and lose nothing |
| The bar of a prop | a little below the middle while the player stands before the prop and looks at it, with `ui_destructible_target` on a dark plate below, in the player's language; only for props with triggers of their own, up to 3.75 m along the ground from the prop. Where between 3.5 and 4 m it ends is an estimate. `strike <prop>` in the console |
| `hero_wounded_treshold`, `player_wounded_treshold` | points of health |
| A large bag | 13% more, to the nearest, at least 1; all 16 counts that were measured. −64 gives 2 for the middle button |

What the description leaves open, and what the engine does there:

- **Crushing** is by the overhead blow only, also from horseback. Runners crush as those who stand; both were [measured later](combat.md#crushing-through-a-block) and are right. One-handed is what the item type says. A shield that is crushed through loses nothing, as −80 does not come.
- **Riders:** as the [description](animations.md#how-far-riders-turn) says after a correction, the arms add to the chest for thrusts, swings from the sides and lances, and nothing for blows from above and blocks, so that the weapon of an overhead turns two thirds as far as the rider looks. A block and a shield stop by where the rider looks, not by where the arm can go, as the original stopped from every side. **Computer riders** look all the way round, begin no blow at somebody whom it cannot reach (how much beyond the limit a sweep still reaches, half a meter, is an estimate), and keep the couched lance within 14° of the way of the horse, as before; how computer riders of the original aim is not known. Thrown weapons that are no javelins go by the javelin, and there are no firearms. **Computer riders who shoot circle with their enemy on the left**, where they can turn farthest; before, they circled either way.
- **Carried things:** a quiver shows on those with its bow or crossbow, a shield on those with a weapon that leaves a hand for it, javelins too. The four ways that were open were measured later and are right.
- **A rider who charges leads the target**, less the more the target comes this way, and not at all head on. With the full lead two who charged each other pulled one another round, and the last digits of their headings decided who got the better of it: on flat ground one end of the field won 82 duels of 100, and 39 of 40 battles of 30 a side. How computer riders of the original charge each other is not known.
- **A mirrored battle still goes with the place.** 30 Khergit horse archers against 30 on the generated field (`random_scene_plain`; steppe and snow have the same ground): one end wins 43 seeds of 48, whichever side stands there. It is the ground: with it turned by 180° the other end wins 21 of 24, and on flat ground the ends are 10 to 14 (the last two without trees). On `quick_battle_scene_1` and `quick_battle_scene_3`, where the scene sets the places, 6 seeds gave 4 to 2 and 2 to 4.
- **Thrown weapons** leave the hand a quarter of a second after the computer has decided to throw, and the aim follows the enemy meanwhile, but never onto a friend. Without this, throwers hit their own side three times as often. How computer players of the original aim is not known.

### Mounting, scenes and things that appear

Written on 2026-12-24 by a session that had only read this specification, the measurements, the engine, the files of the game and the code of the module scripts. Most of these operations have no description; their meaning is taken from their names and from how the scripts of Native and Diplomacy use them, so what follows is an **estimate** unless it says otherwise.

| What | How the engine does it |
|---|---|
| Mounting and leaving horses in a battle (−55, −56) | 1.8 s to get on and 1.6 s to get off, as [measured](triggers-and-callbacks.md). F gets the player on a horse that stands within 1.6 m, or off; computer fighters follow "Mount" and "Dismount" of their group, and go to a free horse within 40 m after the enemy next to them. Who may ride a horse: its difficulty against the riding skill. `mount` and `dismount` in the console |
| The camera of a scene (2001, 2008 to 2012, 2016), 61, 750 | scripts place it and move it, color the picture, and get the usual camera back with mode 0 or at the end of the scene. `director` in the console |
| Animations that scripts ask for | shown as they are, without a turn of the chest. Those whose action has the master flag `0x4000000` keep their last frame until something else begins. Exactly the actions of both modules have it that must not end by themselves: falls, drawn weapons, held blocks, the groom who waits. Wedding animations walk people metres away from where they stand, and the places fit the camera of the script: a test follows the wedding |
| `show_object_details_overlay` | hides the words about what is before the player, until the scene ends |
| What appears in a running scene (1970 to 1974) | agents, horses and props at the place of `set_spawn_position`; items can be [picked up](#weapons-in-hand-things-on-the-ground-and-kicks). A spawned prop has 100 hit points, **Verified** |
| Scripts' mouse in a scene (75) | the middle of the screen plus how far the mouse moved in the frame |
| Agents | relations of two agents over their teams, nothing moving them but scripts, standing animations, looking at a place, knocked down instead of killed |
| Pictures | items given to people in tableaux, banners and shields on scene props, meshes added to carried weapons |

Estimates that could be measured:

- **Mounting:** whether computer fighters who lost their horse look for another without an order (they do not), how near a horse must be (1.6 m), how slow it must be (1.5 m/s).
- **Camera:** what the other arguments of `mission_cam_set_mode` do, whether 0 as the last value of the two animations eases them, what the aperture does, what `position_get_screen_projection` answers behind the camera (−10, −10).
- **`scene_prop_has_agent_on_it`:** over the box around what is solid of the prop, up to 0.5 m above it.
- **`agent_is_in_parried_animation`:** true for the one whose blow was parried.
- **`agent_set_look_target_position`:** the whole body turns while standing.
- **While scripts hold the camera** the bars of the player are hidden and F does nothing. Whom `agent_set_no_dynamics` holds in place, the keys of the player do not move or turn either.
- **Spawned agents:** which team they begin in (0), and that a spawned troop of the player takes over when nobody is the player.
- **Keys and the mouse:** see below.

Not done: `cur_tableau_add_tableau_mesh` (a picture inside a picture), `cur_item_add_mesh` for meshes that bend with a body (cloaks), `scene_prop_fade_out` and `fade_in` fade at once. `agent_set_group`, `agent_ai_set_interact_with_player` and `set_cheer_at_no_enemy` change nothing.

### Weapons in hand: things on the ground and kicks

Written on 2026-12-25 by a writer session, from [items.md](items.md#3-properties-of-items-flags), [scenes-and-missions.md](scenes-and-missions.md#5-scene-prop-types), [combat.md](combat.md#7-kicks-and-shield-bashes), the files of the game and the code of the module scripts, and changed the same day to what was then measured ([items](items.md#8-things-on-the-ground), [kicks](combat.md#71-kicks), [guards](combat.md#a-guard-instead-of-a-blow), [second forms](combat.md#8-computer-players)). The test `weapons_leave_and_come_back_to_the_hands` goes through it in Native and Diplomacy.

| What | How the engine does it |
|---|---|
| Dropping (G) | the weapon in the hand, and with the next press the shield, lies under the feet. A bow or a crossbow takes its arrows or bolts with it, which fall 1 m away, two quivers in two directions. Javelins cannot be dropped, in either form; that throwing axes, knives and stones can is an estimate |
| Picking up (F) | what the player looks at: its name shows up to 5 m along the ground, "Equip" below it within 2.5 m, and 1.5 m up or down (an estimate). The look has to pass within 0.5 m of the thing (an estimate). It takes the first empty slot of the four; with all four taken nothing is offered and nothing is exchanged. A weapon is in the hand at once; arrows join the quivers and the bow stays in the hand. From horseback too (an estimate) |
| Arrows that stick | an arrow, bolt or javelin that sticks joins those that are carried if they are not full, and takes a slot otherwise. Both are estimates: whether the original offers them at all is not known |
| A second shield | goes to the arm, the first one stays in its slot. When the one on the arm is dropped or breaks, the other goes there (an estimate) |
| The fallen | the weapon in the hand, with a bow its arrows, and the shield on the arm, of the killed and the stunned: they lie where the hands are 3.1 s after the hit. The original takes 2.6 to 6.5 s, mostly 3.1; we always take 3.1. Horses leave nothing. The slots of the agent keep what they had, so the campaign loses nothing |
| What the scripts see | items of the scene and spawned items are prop instances after the props of the scene: `scene_item_get_num_instances` and `_instance` count those of the scene file, `scene_spawned_item_...` those of `spawn_item` and what the player has dropped, not what the fallen left. `try_for_prop_instances` with −1 and the sort 7 lists the former (that dropped things are among them is an estimate), with 9 what the fallen left. `replace_scene_items_with_scene_props` swaps those of the scene |
| What stays | arrows, bolts and javelins that stick in the ground or in things (at most 300, stones leave nothing) and what fighters drop go after `mission_object_prune_time`; items of the scene and of scripts stay. The flag `0x2000000000` cannot be picked up |
| How it lies | the mesh of the inventory, turned onto its flattest side. A dropped shield loses the arms that were painted on it, and either face may be up |
| Shields on the arm | stay there when the weapon is gone; who has put the arms away carries the shield on the back. Before, a shield on such a person was drawn on the arm and on the back at once |
| Two quivers of the same arrows | now hold twice as many; before, the second one was not counted |
| Computer fighters | pick up nothing and drop nothing, as measured |
| A second form (X, `0x20000000`) | the next item of the module; it is drawn like a weapon. Computer fighters with javelins that are spears take the spear if the enemy is within 3 m when they first choose (between 3 and 6.9 m nothing was measured), and change to it when the enemy comes within 2 m afterwards. They throw again when the enemy is more than 10 m away, which is an estimate: in the original nobody did, but the enemies stayed near. With the last javelin the hand is empty. Scripts see the item of the form in use |
| A guard during a blow | asked for in the first half of a blow it breaks the blow off and stands in the next step; later it comes after the blow. That the limit is half of the blow at other speeds too is a hypothesis. A throw is not broken off, since that is not known. A blow that is held back is called off |
| Unbalanced (`0x800000000`) | the guard comes 0.067 s late, so the limit in a blow is that much earlier |
| Ammunition that is used up (`0x400000000`) | `agent_refill_ammo` leaves it |
| Cannot block (`0x4000`) | the player is told `ui_cant_be_used_to_block` on pressing the guard |
| Kicks (E, `agent_set_kick_allowed`) | on foot, not in the air, from standing or guarding: `kick_right_leg` at once, 0.7 s. It lands after 0.35 s and until 0.45 s still meets someone who comes near. It reaches 1 m, from 15 degrees left to 30 right of the look (where it ends between the measured angles is not known), and does 3 + strength / 3 against the armor at the hips (bone 0); nothing else counts. No guard helps and a readied blow is lost. Whoever is met reels for 0.85 s with `strike3_abdomen_front`, also without damage, and is pushed about 1.75 m in 0.7 s. **Estimates:** the damage is blunt, which of the three kinds comes closest to the measured numbers behind armor (so it stuns rather than kills); friends and horses are met too (horses lose health and do not reel), riders are not; the kicker stands still |
| Computer fighters and kicks | do not kick, as measured (60 s of fights) |
| Animations of scripts | go over the pose of the act, such as a raised guard, until they end or the act changes. So the shield bash of Diplomacy (`shield_bash` while guarding) is seen. A kick that a script starts by its animation hits nobody, as in the original |

Not done: `scene_allows_mounted_units` (only a script of multiplayer servers asks), and a `prepare_kick` action of a script does not go on to the kick as in the original. The kick of the original is a whole-body action whose direction and reach come from its animation; here they are the measured constants.

Estimates that could be measured: picking up for riders, and how near the look has to pass a thing; whether the original offers arrows that stick, and whether they join a quiver; what happens to the second shield when the one on the arm is gone; whether throwing axes and knives can be dropped; whether computer fighters pick up in a real battle (they did not without flags of a mission); the kind of damage of a kick, and whether it meets friends, horses and riders; whether a throw can be broken off with a guard, and where the limit is in blows of other speeds; what throwers choose between 3 and 6.9 m; which sort dropped things have in `try_for_prop_instances`.
### Files of a module, ground and sky

| What | Now | Why |
|---|---|---|
| `flora_kinds.txt`, `ground_specs.txt`, `skyboxes.txt`, `item_modifiers.txt`, `skeleton_bodies.xml`, `font_data.xml` | the module's own in its `Data` folder, or else the game's | from the files of Diplomacy: its skies and plants are named only in its own, and its `module.ini` does not load the skies of the game. **Estimate** for the two files that no module at hand has |
| A ground texture that is not BC1 of 1024 by 1024 with all levels | resampled and compressed again, what the file has in that shape is taken as it is. The alpha of BC3 and uncompressed textures is dropped | how the original draws a ground of another size is not known |
| A ground texture that cannot be read | magenta, the other grounds stay; a warning | choice of Warhorn |
| A sky without its texture or its mesh | the color of the haze, or nothing; a warning | choice of Warhorn |

The console command `outdoors` lists the textures of the ground and the sky with their size and format.

Missing in the files of the game itself: the flora mesh `mb_test1` of Native and the outer terrains `outer_terrain_plain_1`, `outer_terrain_plain_farmountain` and `outer_terrain_snow_farmountain`, which scenes name and no resource holds.

### Keys and the mouse

Scripts see the keyboard, the buttons of the mouse and the wheel by scan codes, in scenes, presentations and on the map. Nothing of this is measured, except where a row says so.

| What | Now | Why |
|---|---|---|
| `key_clicked` in a trigger that looks seldom | each trigger sees every press once: those since it looked last, also while it waited to be armed again. A presentation sees those since it ran last | **Estimate** |
| Events (`ti_tab_pressed` and the like) | see the presses of the current frame | **Estimate** |
| Console open, a name being typed, window not in front | every key counts as up, and what was held has to be pressed anew; the same after another screen or scene | choice of Warhorn |
| `omit_key_once` | the game does not heed the key until it has been let go once; scripts still see it | **Estimate** |
| Game keys | the keys of the options page, which cannot be changed yet. The scripts show what 1, 4, 6, 7, 19 and 22 to 28 are for; the other numbers are **Estimates** | |
| While scripts hold the camera | the game does not heed the keys of the keyboard that scripts ask about, so a free camera does not also walk the player; the buttons of the mouse still strike | choice of Warhorn |
| What a script shows when Backspace is pressed in a battle | seen over the battle, which goes on; the menu of orders comes and goes with it, see [below](#presentations-over-a-scene) | **Estimate** |
| F4 to F7 at the top of the menu of orders | closes it, so that a menu that a script draws at the same place is read | **Estimate** |
| The second parameter of the frames of a presentation | milliseconds since it started | from the scripts of both modules, which wait for 200, 285 or thousands |
| `position_get_rotation_around_x`, `y` and `z` | whole degrees whatever the fixed point multiplier is | measured for z with 1 and 100; for x and y from the scripts of both modules, which turn positions by what they read while the multiplier is 100 or 1000 |

The numbers 248 and 253, which presentations ask about, are never pressed: probably a gamepad.

### Presentations over a scene

Written on 2026-12-24 under the same conditions. Nothing of this is measured: the files say what the overlays are and what the scripts do when one is used, not how the original treats the mouse, the fight and the windows meanwhile.

| What | Now | Why |
|---|---|---|
| Which presentation gets the mouse | one that a script starts in a battle, unless its flags have `0x1`. Those that only show something (counters, the scoreboards, the display of Diplomacy's formations) have it and leave the mouse to the fight | **Estimate** from the files: in both modules the flag is set on what missions keep up for reading and not on the map of a battle |
| While it has the mouse | the cursor is shown and free, the mouse neither turns the view nor strikes, guards or changes weapons; keys do what they did. A button that was down when the presentation closed counts for nothing until it is let go | **Estimate** |
| The battle meanwhile | goes on | **Estimate**: nothing in the scripts stops it, and they keep the map up to date while it runs |
| The menu of orders | not shown while a presentation has the mouse, as the buttons of the map are where its lines are | **Estimate** |
| Groups that the map chooses | the keys give orders to the group that `team_set_order_listener` left chosen for the player's team; when the map has several chosen, its scripts name everyone (all of them) or the first. A group that a script chooses and drops with -1 at once changes nothing | the scripts of both modules; several listeners at once are not kept |
| Words over a button | do not keep the mouse from it | **Estimate** |
| Listbox overlays | the items stand in a column with its foot at the position of the overlay, the first on top, 0.225 of the screen wide and 0.029 high each at size 1, dark letters on a pale ground; the chosen one is marked | **Estimate**: the two- and four-line lists of the module line up this way |
| `overlay_set_color` on meshes and image buttons | tints them; the alpha applies as well. Without it the plan of the field stays white | from the scripts, which color one dot mesh per side and group |
| `overlay_set_mesh_rotation` | turns the mesh around its origin by the turn around the vertical axis of the position, counter-clockwise | **Estimate** |

In the map of a battle, groups of shooters that see an enemy within range go on shooting and walk to a new place only when nobody is in sight, as with the orders of the keys. What the original does is not known.

### Words about what is before the player

Written on 2026-12-25 after pictures of the original and of Warhorn by the user of this project ([what they show](interface-and-effects.md)).

| What | Now | Why |
|---|---|---|
| The plate | place, size, letters, colors and ornaments as in the pictures | measured in them |
| People | the name within 10 m, with "Talk" within 2.6 m. In battles there are no names from afar | the pictures have a name alone at about 6 m; the distances are **Estimates** |
| Doors | the name within 30 m, with "Go" within 3.5 m, and not if the door is behind the player | one picture before a door; the rest is an **Estimate** |
| Horses | the name of the horse with "Mount" or "Dismount" | the words are in the files of the game, how they are shown was not seen: **Estimate** |
| Props that can be used | "Use", or what `game_get_use_string` says | the same |

### Parties on the map

Written on 2026-12-25 after pictures of the original by the user of this project ([what they show](world-map.md#5-icons)).

| What | Now | Why |
|---|---|---|
| Numbers beside parties, their place, size and color | as in the pictures. Wounded people count, those who have joined the party do not | the pictures; who counts is an **Estimate** |
| Flags | wave with 9 frames in a second, also while the game is paused | their meshes have the frames; the speed and the pause are **Estimates** |
| Ctrl and Space | time passes ten times as fast while both are held, also when the player stands; a rest is as fast as well, if it is not faster on its own | ten times is from the guide; that they are held, and what they do to a rest, are **Estimates** |
| Shadows | of icons without the flag `0x1`, up to 60 units from the camera, from our sun and moon. Trees keep soft spots | their direction and length by the hour were not compared |

### Figures in windows

Written on 2026-12-25 after two pictures by the user of this project, and the older ones ([what they show](interface-and-effects.md#5-meshes-and-tableaus)).

| What | Now | Why |
|---|---|---|
| Size, place, shadow and hands | as in the pictures; the shadow is 1.57 times as wide in the bags, too | measured in them. The figure in the party window was not compared |
| Light | the direction and color of the sun come from the scripts, the color of the light around as well. A weak lamp behind the camera is added, and colors are not compressed | **Estimate**: how bright they are was chosen by comparing hair, skin and boots |
| Detail | full meshes for the figures and for what they wear and carry, horses too, at any size of the picture; the partner in the frame of a conversation as well. People in scenes, on the map and in battles choose as before. `detail` in the console counts the figures of windows apart | **Verified** in the original ([section 5](interface-and-effects.md#5-meshes-and-tableaus)) |
| Relief and gloss | from the textures of the materials, in windows, scenes and battles ([PLAN.md, 3.1](../PLAN.md#31-brf-meshes-materials-animations-collision)) | the relief is **Verified** in pictures of a leather armor; how strong and how wide the gloss is, is an **Estimate** fitted to them |
| Wrinkles, mirrored pictures on blades | none | the original shows wrinkles; not done |
| Edges of hair and beards | hard: a pixel is there or not | soft in the original; not done |
| Previous and Next in the character window | our own buttons, for the companions | the user of this project wants to keep them |

### Can be done now

Measured on 2026-12-24. It needs scripts to run while the world is only read, and matters only to scripts that count or change something, so it was left out.

| What | Now | Original |
|---|---|---|
| `game_get_skill_modifier_for_troop` | asked each hour and when a window opens or closes | asked whenever a skill is needed |

Still open after `feat-weapons-in-hand`: skills are read inside a running script (`party_get_skill_level` and others) and by code that only reads the world, and neither can run a script today. Asking there needs the script machine to run a script within an operation, a larger change.

### Not measured

These come from the pages and posts of modders (**Source**), or came up while the events were built.

| What | Now | How to measure |
|---|---|---|
| What crushes at a gallop | the same law as for others | riders with hammers at blocks that hold until the blow lands |
| Why people who run straight at a shield crush less often | they crush as others | runners from several sides |
| What −28 is told for a fall, a couched lance and a missile of a script | −1 for a fall | hits that really hurt somebody |

What was in this table before is measured. Warhorn had it right already: the last trigger of −28 that answers counts, bolts in a large bag are counted as arrows, and a shield does not show on somebody who has only weapons for both hands.

### Scripts and settings of the module

Written on 2026-12-24 by a session that had only read this specification, the measurements and the files of the game. The meanings of the keys of `module.ini` are **Source**, not measured, and so is what follows from them; `ini` in the console lists the keys of the module with their values and whether the engine reads them.

| What | How the engine does it |
|---|---|
| The menu on a right click on the map, the text of info pages, the lines of the character report (button "Statistics"), the name of the party of the player | the scripts of the module are called. `context <party>` and `statistics` in the console |
| Words next to a usable prop | `game_get_use_string`, only where `can_use_scene_props_in_single_player` is 1 |
| Kill counts of the player (`get_player_agent_kill_count`, `get_player_agent_own_troop_kill_count`) | of the whole campaign, saved with it, killed and wounded apart |
| Levels and party limits | the keys for points per level, attribute per skill level, experience for upgrades, and, for modules without the scripts, the limits of soldiers and prisoners |
| Map | `map_max_distance` for the camera, the speeds of river and sea move their pictures, `show_faction_color` |
| Screens | the tutorial button, `has_single_player`, the proficiencies of the character window, `show_quest_notes`, `maximum_number_of_notification_messages` |
| Scenes and controls | plus and minus move the camera where allowed, `far_plane_distance`, `blood_multiplier`, no blow in a jump on foot, riderless horses that flee, `battle_size_min` and `battle_size_max` as ends of the option |

What is estimated or not done, and why:

- **The most of the size of battles** is never lowered by a module: it stays 150 where the module names less, and Diplomacy raises it to 450. Modules may raise the least. `--size` on the command line has no limits.
- **Water:** the pictures drift by the speeds of the module as parts of the picture per second, along its axes. The unit and the way the numbers point are estimates. The directions and the wave rotation are not used.
- **Camera:** half a meter for each press of plus or minus, from 1.5 m nearer to 4 m farther. Which of the keys moves which way is not known.
- **`far_plane_distance`** also draws the sky nearer. **`level_boundary_multiplier`** multiplies the experience that upgrades need, not the table of levels.
- **Riderless horses** run from people within 30 m; the distance is an estimate. Horses that stand without a rider for other reasons do not run.
- **Kill counts:** whether the original counts the practice fights too is not known, here everything counts. Whether the leader counts in `base_companion_limit` is not known either.
- **Props with a use trigger** can be used by the player whatever `can_use_scene_props_in_single_player` says, as before. The key decides only whether the words come from the script.
- **The popup** of the map is drawn as a dark box with the words of the module; how the original draws it is not known. −7 ("Move here") and −6 ("Accompany") are read from the words of both modules.
- **Info pages:** where the script writes lines, they are shown; else the text of the record. How the original joins the two is not known.
- **Tutorial:** `change_screen_quit` leads back to the menu of the game. Outside the tutorial it still ends the program.
- **Voices of conversations:** the last field of a line of `conversation.txt` names the sound. Every line of both modules says `NO_VOICEOVER`, so there is nothing to play, and nothing was built.
- Left out: `map_min_elevation` and `map_max_elevation` (unit unknown), tracks, custom battles, multiplayer, hints while loading, faces, zoom, forced particles, `disable_force_leaving_conversations` (Tab does not end conversations).
- [All keys and whether they are read](module-ini.md).

## 4. Still unknown

Neither the guide nor the files tell: how computer players decide; falls; accuracy; speed of horses; how sides share the battle size; how proficiencies grow by practice; how items lose their modifiers; at what odds parties flee; the border of generated scenes; how upper and lower body are blended.

These stay in [PLAN.md, 3.7 and 3.9](../PLAN.md#37-what-the-files-do-not-contain).
