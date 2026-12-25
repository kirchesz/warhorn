# Triggers and scripts that the engine calls

When code of a module runs. [How to read the marks](README.md#how-sure-we-are).

## 1. Two shapes of trigger

| | Fields | Where |
|---|---|---|
| Simple | interval, code | `simple_triggers.txt`, items, props, icons, presentations |
| Full | interval, delay, rearm, conditions, consequences | `triggers.txt`, mission templates |

Intervals are hours of game time on the map and seconds in a mission. They may be fractions. A negative interval is the number of an event.

A full trigger works like this:

1. Every *interval* the conditions run. No conditions means "yes".
2. If they succeed, the consequences run *delay* later.
3. Then the trigger sleeps for *rearm*. The value `100000000` means that it never wakes up again. **Verified** in the files.

### Times

- Interval 0 means every frame. On the map that includes frames while time stands still.
- **After the consequences, interval and rearm are added.** **Verified** in missions: with interval 2, delay 1 and rearm 3 the consequences come every 6.05 s, with 2, 0 and 3 every 5.03 s, with 3, 0 and 2 the same. Warhorn does the same.
- **First check.** In a mission, triggers with an interval above 0 are first checked at a random moment before the first interval is over. **Verified**: one with an interval of 5 s began at 2.9 s, those with 2 and 3 s between 1.2 and 1.8 s. The guide says "within the first second". Warhorn does the same in missions and waits one interval on the map. How it is on the map is **Unknown**; the guide says only that the time of triggers has something random about it.
- **Events** ignore the delay. Rearm works for them, so an event can happen once only.
- Triggers that are due together run in the order of the file. This is said of missions. The order between simple and full triggers of the map is **Unknown**.

### The beginning of a mission

1. Event −19, before anything exists in the scene.
2. People appear, and event −25 runs for each of them.
3. At 0.2 s the triggers of interval 0, then event −20, then −24 where a battle window opens. **Verified** in one mission.
4. The other timed triggers, each at a random moment of its first interval.
5. Events, when they happen.

A trigger can start another mission from its conditions. From its consequences the player would first come back to the menu.

## 2. Events

The numbers are those in the files. "Used" counts triggers in Native and Diplomacy. **Ours** says whether Warhorn runs them.

Names come from the guide; which number belongs to which name follows from the records and the code that use it. Numbers that neither module uses are marked "?": they are from memory of the published `header_triggers.py`, and so is the order of the parameters of events that Warhorn does not run yet. Check both before use.

Code reads parameters with `store_trigger_param`. Some events take an answer with `set_trigger_result`.

### Campaign

| Number | Event | Used | Ours |
|---|---|---|---|
| −5 | simulate a battle between parties. Empty in both modules; the script `game_event_simulate_battle` replaces it | 1 / 1 | the script only |
| −6 | parties meet. Empty too; `game_event_party_encounter` replaces it | 1 / 1 | the script only |
| −70 | a map icon is set up. 1: party | 3 / 3 | yes |

### Missions

| Number | Event and parameters | Used | Ours |
|---|---|---|---|
| −8 | a question was answered. 1: 0 for yes, 1 for no | 24 / 29 | yes |
| −15, −16 | multiplayer: a player joined, the mission ends | 18 / 16 | no, multiplayer |
| −19 | before the mission starts | 40 / 234 | yes |
| −20 | after the mission has started | 11 / 66 | yes |
| −21 | Tab was pressed. A result of 1 lets the player leave | 50 / 56 | yes |
| −22 | the key for the inventory was pressed. A result of 1 allows it | 36 / 42 | yes |
| −23 | Escape was pressed, in multiplayer only | 9 / 8 | **no** |
| −24 | the battle window opened. Native starts the presentation of the arena and the tutorial here | 9 / 9 | yes |
| −25 | an agent appeared. 1: agent | 42 / 146 | yes |
| −26 | an agent was killed or knocked out. 1: victim, 2: who did it, 3: whether only wounded | 17 / 37 | yes |
| −27 | an agent was knocked down in practice. 1: victim, 2: who did it | 1 / 1 | **no** |
| −28 | an agent is hit. 1: victim, 2: attacker, 3: damage; `reg0` the item, `pos1` the place. The result replaces the damage and may exceed all limits. 4: the bone, 5: the missile or −1. It also comes for horses and for damage that a script deals, before −26 (**Verified**, more [below](#what-28-is-told)) | 1 / 59 | yes |
| −29 | the player leaves (multiplayer cooperative) | 1 / 0 | no |
| −30 | the player reaches the edge | 5 / 5 | yes |
| −53, −54 | an item is picked up, dropped. Multiplayer only: with triggers on the items neither came when the player picked up and dropped them, nor when their owners fell and [left them](items.md#8-things-on-the-ground) (**Verified**) | 0 / 0 | no |
| −55 | an agent mounts. 1: agent, 2: horse. **Not for riders who appear in the saddle** (**Verified**). It came 1.8 s after the order to mount | 0 / 46 | yes |
| −56 | an agent dismounts, 1.4 to 1.8 s after the order, also because the horse died; then −26 for the horse follows (**Verified**). 1: agent, 2: horse | 0 / 4 | yes |
| −57 ? | an agent takes an item in the hand. 1: agent, 2: item | 0 / 0 | no |
| −58 | an agent puts an item away. 1: agent, 2: item | 0 / 6 | yes |
| −71 ? | the player gives an order | 0 / 0 | no |

#### What −28 is told

**Verified** with two triggers of −28 in one mission (`rest-1.174.log`):

| What hits | `reg0` | Parameter 5 |
|---|---|---|
| a weapon in the hand | the weapon | −1 |
| an arrow or bolt | the bow or crossbow | the arrows or bolts |
| a javelin | the javelin | the javelin |
| fists, the charge of a horse | −1 | −1 |
| `agent_deliver_damage_to_agent` | the item it was given, else −1; the bone is 0 | −1 |

- **The attacker of a charge** is the horse, not its rider.
- **Of several triggers the last that answers counts.** With 10 from the first and 20 from the second the victim lost 20, the other way round 10; with an answer from only one of them, that one. 0 is an answer: nothing is lost, unless a later trigger says otherwise.
- **All are told the same damage**, the one before any answer.
- What a fall and a missile of `add_missile` are told is **Unknown**: neither hurt anybody in these experiments. How it is for a couched lance was not seen either, as only the horses hit.

### Props

| Number | Event | Used | Ours |
|---|---|---|---|
| −40 | the prop is set up. 1: prop in the scene | 43 / 61 | yes |
| −42 | it is hit. 1: prop, 2: damage. The result replaces the damage, see [props](scenes-and-missions.md#destroying) | 17 / 19 | yes |
| −43 | it is destroyed. 1: prop, 2: who did it | 13 / 17 | yes |
| −44 | somebody has used it. 1: agent, 2: prop | 16 / 15 | yes |
| −45 | it is being animated, every frame. 1: prop, 2: the time that is left, in hundredths of a second (**Verified**). Siege ladders | 5 / 5 | yes |
| −46 | its animation is over. Siege ladders | 5 / 5 | yes |
| −47 | somebody begins to use it | 1 / 0 | no |
| −48 ? | using was broken off | 0 / 0 | no |

### Items

Horses, boots and gloves do not get −50.

| Number | Event | Used | Ours |
|---|---|---|---|
| −50 | the item is set up, in a scene or in a window. 1: agent or −1, 2: troop or −1 | 30 / 56 | yes |
| −51 | the weapon is used, at the moment of the release. 1: agent; `pos1` the weapon | 2 / 0 | yes |
| −52 | a missile lands. 1: shooter, 2: what it hit; `pos1` the place. Belongs to ammunition and thrown weapons, not to bows | 0 / 8 | yes |
| −80 | a shield is hit. 1: who holds it, 2: who struck, 3: damage to the shield, 4: weapon, 5: missile. The result replaces the damage **before** resistance and skill, see [combat](combat.md#3-blocks-and-shields) | 0 / 35 | yes |

What a missile hit (parameter 2 of −52): 0 ground, 1 enemy, 2 moving prop, 3 object of the scene such as a tree or the room, 4 resting prop, 5 blocked, 6 parried, 7 met by a blow (chamber), 8 friend, 9 neutral, 10 under water.

### Presentations

| Number | Event | Used | Ours |
|---|---|---|---|
| −60 | the presentation starts | 49 / 72 | yes |
| −61 | every frame | 37 / 45 | yes |
| −62 | an overlay was pressed or changed. 1: overlay, 2: value | 27 / 51 | yes |
| −63 | the mouse enters or leaves an overlay. 1: overlay, 2: 0 on entering, 1 on leaving | 3 / 10 | yes |
| −64 | a mouse button on an overlay. 1: overlay, 2: button, 0 left, 1 right, 2 middle (**Verified**) | 1 / 1 | yes |

## 3. Scripts that the engine calls by name

The guide has only an outline of this chapter. The list was made from `scripts.txt` of both modules; meanings come from the code of the scripts. They read parameters with `store_script_param` and answer with `set_trigger_result` or `set_result_string`.

### Used by Warhorn

| Script `game_…` | Purpose |
|---|---|
| `start` | a new campaign |
| `event_party_encounter` | the player meets a party |
| `event_simulate_battle`, `event_battle_end` | a battle without the player goes on, is over |
| `event_detect_party`, `event_undetect_party` | a party comes in sight, goes out of sight |
| `event_buy_item`, `event_sell_item` | trade |
| `get_item_buy_price_factor`, `get_item_sell_price_factor` | percent of the price |
| `get_item_extra_text` | extra lines of the description of an item. Called for each line; the result is its color |
| `get_troop_wage`, `get_total_wage` | wages |
| `get_upgrade_xp`, `get_upgrade_cost` | experience and money for an upgrade. The original asks for the cost of every path several times, so the script must not change anything |
| `get_prisoner_price`, `check_prisoner_can_be_sold` | the slave trader |
| `get_party_companion_limit`, `get_party_prisoner_limit` | limits of the party |
| `get_date_text`, `get_money_text` | texts |
| `get_troop_note`, `get_center_note`, `get_faction_note`, `get_quest_note` | notes |
| `get_skill_modifier_for_troop` | 1: troop, 2: skill; what books of reference add. Asked about 200 times per hour on the map for the player and up to about 130 times for others, also whenever a script reads a skill (**Verified**) |
| `get_party_speed_multiplier` (Diplomacy) | percent of the speed of a party |
| `check_party_sees_party` (Diplomacy) | whether one party sees another, see [sight](world-map.md#3-sight) |
| `context_menu_get_buttons` | the menu on a right click on the map. 1: party. Buttons are added by the script; in both modules −7 is "Move here" and −6 "Accompany" (read from their words) |
| `event_context_menu_button_clicked` | 1: party, 2: the number of the button. Numbers other than −7 and −6 come here |
| `get_info_page_note` | text of an info page. 1: page, 2: line; an answer of 1 means the line is in `s0`. Both modules answer 0, and the text of the record is shown |
| `get_statistics_line` | lines of the character report. 1: number of the line; `set_result_string` ends the list when it is not called |
| `get_use_string` | the words next to a usable prop. 1: prop instance, the words in `s0`. Asked only where `can_use_scene_props_in_single_player` is 1 |
| `reset_player_party_name` | the party of the player gets its name, after the player has named the character |

### Not used by Warhorn yet

| Script `game_…` | Purpose | What is missing without it |
|---|---|---|
| `get_join_cost` | the price of a mercenary | the screen for hiring |
| `get_morale_of_troops_from_faction` | morale of soldiers of one faction | desertion, morale report. Warhorn has neither, so nothing would ask |
| `get_scene_name`, `get_mission_template_name` | names for the custom battle | in both modules they serve multiplayer; Warhorn has neither |
| `on_disembark` | leaving a ship | ships |
| `quick_start` | start of a custom battle | |
| `enable_cheat_menu`, `get_cheat_mode`, `get_console_command` | cheats and console | |
| `receive_url_response` | answer of a web address. Warhorn should **not** call the network for a module | |
| `receive_network_message`, `set_multiplayer_mission_end` and other `multiplayer` ones | multiplayer | not planned |

## 4. Which side has the last word

The module sets the frame, the engine fills it. Three patterns come back everywhere:

- The engine has a rule and **asks a script to adjust it** (prices, wages, speed).
- The engine has a rule and **the script replaces the result** (damage to people, damage to shields).
- The engine has nothing and **waits for the script** (tactics, reinforcements, the end of a battle).

A rule of Warhorn must therefore be found in the same place, or modules that change it do not work.
