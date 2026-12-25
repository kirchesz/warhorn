# Interface, music, sound and effects

[How to read the marks](README.md#how-sure-we-are).

## 1. Conversations

A line has a partner, a state in which it can be said, conditions, text, the next state, consequences and the name of a sound file for a voice.

1. A conversation has a state. The first one says how it began.
2. When the other person speaks, the **first** line from the top is taken that fits partner, state and conditions. When the player speaks, **all** that fit are offered.
3. After the choice, the consequences run and the state becomes the next state of the line. `close_window` ends the conversation.

| First state | When |
|---|---|
| `start` | speaking to somebody in a scene, or meeting a party |
| `party_encounter` | the guide names it for parties on the map; Native uses `start` there |
| `party_relieved` | the player has helped a party to win |
| `prisoner_liberated` | a hero was freed from the enemy |
| `enemy_defeated` | a party led by a hero was beaten |
| `event_triggered` | a script began it |

The partner is a troop, anybody, or any party of a template; or it says that the player speaks or a third person, who must be present. Options of a line: goes on by itself without being seen; may take more than one line of text (answers of the player shrink otherwise); repeats itself for every faction, party, troop, or up to 100 or 1000 numbers, at most 1024 times. Values are in [PLAN.md, 3.4](../PLAN.md#34-module-text-files).

Conditions run for every line that is tried, so they often prepare the text as well. They run again whenever the list is made.

No line of our two modules has a sound (all say `NO_VOICEOVER`, **Verified**), and Warhorn does not play any.

`dialog_states.txt` begins with the first states and `close_window`, followed by names that open windows of the engine: `trade`, `exchange_members`, `trade_prisoners`, `buy_mercenaries`, `view_char` and others (**Verified** as names).

## 2. Menus

When a menu opens, its code runs, then the conditions of every option. The consequences of an option run when it is chosen. The first menu belongs to the start of a new game.

| Flag | Meaning | Checked with |
|---|---|---|
| `0x1` ? | for joining a battle | |
| `0x10` | takes the first option at once | three places without a menu of their own |
| `0x100` | keys for inventory, party and character work | village, town, encounter |
| `0x200` | these keys do not work | start of a game, after a battle |
| `0x1000` | fits the picture to the shape of the screen | camp, town |
| upper 32 bits | color of the text | |

## 3. Quests, notes, info pages

- A quest has a name, flags and a description. Flags: shows its progress in percent; is a random quest. Everything else is in slots and scripts.
- Info pages are the "game concepts" of the notes. Scripts can replace their text.
- The list of notes is sorted by the alphabet, by the engine.

## 4. Presentations

| Flag | Meaning | Checked with |
|---|---|---|
| `0x1` | only shows something; the game goes on and the mouse is not caught | counters, messages |
| `0x2` | ends only when a script ends it, not by Escape | battle designer, team selection |

- Text flags by name: left, right, center, one line, double spacing, vertical center, outline, scrollable in two styles. The guide describes none; see [PLAN.md, 3.4](../PLAN.md#34-module-text-files) for what we have found.
- Colors are `0xAARRGGBB`.
- The guide says that only one presentation is active at a time.
- Usable props show their words below any overlay.
- The third number of `show_item_details` is the price in percent of the value: with 100 the box showed 163, with 200 it showed 326. With 0 it says that the item is a default one and free (**Verified**). Warhorn shows no price then.
- What the player looks at has its name on a dark plate in the lower half of the screen, and below it, in larger orange letters, what F does: "Talk", "Go", "Equip". From farther away there is the name alone. **Verified** in pictures at 1280x960: the plate is as wide as its longest line and 0.021 more, its top is at 0.258, its foot at 0.209 with one line and at 0.178 with two; the letters have the sizes 0.027 and 0.035 and stand at 0.229 and 0.193. Half of the light comes through. The corners are `frame_corner_a` to `frame_corner_d`. The names of doors keep their full stop.
- The crosshair is drawn by the engine; its size comes from accuracy and damage of the weapon and grows while aiming badly.

## 5. Meshes and tableaus

- `meshes.txt` gives a name to a mesh with its place, rotation and scale. One flag draws it later than others.
- A tableau has a sample material, a size in pixels, the corners of a mesh that is made for it (divided by 1000) and code that puts the picture together.
- Boots, gloves and horses cannot have one, since they get no event −50.
- Figures in windows are tableaus, too: the module sets the camera and the sun. **Verified** in pictures at 1280x960 of the character window, the bags and the notes: the camera of the script fits. Whoever stands there has fists and arms put away, and the full mesh, whatever the size of the picture.
- The place of the figure in `game_variables.txt` gives its lower left corner. Its size is another one than written there: in the character window as wide and 1.335 times as high (0.27 x 0.534), in the bags 1.06 times as wide and 1.08 times as high (0.18 x 0.27). Both have the proportions of the camera, 4 to 8 and 4 to 6. **Verified** to about 1 %; why the sizes differ is **Unknown**.
- The shadow below, `chr_win_shadow`, has the corner and the height that are written there, and is 1.57 times as wide in the character window. **Verified**. In the bags it was 1.52, less exactly.

## 6. Music

Values are in [PLAN.md, 3.6](../PLAN.md#36-textures-sound-shaders-saves).

A track has flags for when it may **start** and when it may **go on**.

- Scripts set a situation and one or more cultures. A track may start if it has the situation and one of the cultures. No culture in the flags means all.
- When the situation or the culture changes, the track goes on if the second set of flags allows it, else it fades out and another one is drawn. What allows a start also allows going on; the compiler adds it.
- Situation 0 lets the music fade out.
- Other flags: repeats; starts at once, without the pause between tracks; plays to the end whatever happens; lies in the folder of the module (`0x10000000` ?, not used in our modules).
- A script can play a track directly.
- Only the title music is chosen by the engine.
- In Native, battles look every 30 seconds whether the situation has changed; "ambushed" means odds worse than two to one. The map sets travel music every hour of the game.

## 7. Sounds

| Bits | Meaning |
|---|---|
| `0x1` | the same loudness everywhere |
| `0x2` | repeats |
| `0x4` | starts at a random place |
| `0x8` | read from the disk while playing. Not used in our modules |
| 4–7 | priority, 1 to 15 |
| 8–11 | loudness, 1 to 15 |

- A sound may have up to 32 files; one is drawn.
- If there are more sounds than channels, those with the lowest rank give way. The rank grows with the square of the priority and falls with the distance: it is multiplied by 3.5 / (3.5 + d). The priority makes up 45% of it.

## 8. Particles

Rate, life, damping, gravity (negative rises), size and strength of turbulence; two keys each for alpha, red, green, blue and size; box, speed and spread at the start; rotation and its damping.

- A key is a time (0 birth, 1 end) and a value. Between the keys the value goes evenly, outside it stays. **Alpha alone starts from 0 at time 0** and grows to the value of its first key. Warhorn does the same.
- Flags with their users in Native; the names are **Source**, that these are the values is **Hypothesis**:

| Flag | Name | Users |
|---|---|---|
| `0x2` | always emits | rain, fire, smoke |
| `0x10` | direction in the world, not of the object | rain, snow, torches |
| `0x20` | starts at the water | the three splashes |
| `0x100`, `0x200`, both | how the picture faces the viewer: flat, in space, as a drop | rain, dust, blood |
| `0x400` | turns along its movement | sea foam |
| `0x1000`, `0x2000` | random rotation, random size | snow, blood, dust |
| `0x10000` | turbulence only sideways | dust of hooves |
| `0x20000` ? | the next system is the simple version for far away | |

## 9. Post effects

A record has flags, a type of tone mapping (0 to 3) and twelve numbers:

| Group | Values |
|---|---|
| 1 | range of HDR, exposure, factor of the average brightness, factor of the greatest brightness |
| 2 | threshold of the glow, power after it, strength of the blur, amount of the blur |
| 3 | factors for ambient light, sun and gloss; one unused |

What the types of tone mapping are is **Unknown**. Warhorn uses only strength and threshold of the glow.
