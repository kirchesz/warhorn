# Resources, translations, errors, the editor

[How to read the marks](README.md#how-sure-we-are). The bytes of a BRF file are described in [PLAN.md, 3.1](../PLAN.md#31-brf-meshes-materials-animations-collision); this file is about what they are used for.

## 1. Files

- BRF is the usual form. The original also reads TRF, a text form of the same, and converts it to BRF if it is newer. Neither of our modules has any. Warhorn does not read TRF.
- **Order.** The original resolves names while it loads: textures and shaders before materials, materials before meshes, skeletons before animations and before meshes with bone weights. A module with a wrong order loses things in the original. Warhorn resolves names after loading, so it shows more than the original would.
- Names with capital letters are different names, unless `module.ini` says otherwise.
- A mesh has at most 65535 vertices. Only front faces are drawn.

## 2. Models of several meshes

| Name | Meaning |
|---|---|
| `helmet` | the model |
| `helmet.1`, `helmet.2` | more parts, usually with other materials |
| `helmet.lod2` | the simple version for far away, see [scenes-and-missions.md](scenes-and-missions.md#7-level-of-detail) |
| `helmet.lod2.1` | the second part of that version |

This works for items and props. Map icons and bodies for collision have one part only. Faces have a material of their own for far away, which ends in `.LOD`.

## 3. Vertex animation

A mesh can have frames that move its corners. All frames share triangles, texture coordinates, bone weights and colors. The time of a frame is only a number to find it by, not a time.

The guide says that the first frame is never used by the original and is there for the tools. In the files this is the plain mesh, which is stored apart from the frames, so the table starts with the frame after it.

The meaning is **Source**. The times are **Verified**: they were counted in all item meshes of Native in `CommonRes`.

| Mesh | Times in the files | Frames |
|---|---|---|
| map icon | 1, then 100 to 140 | standing, then the walk |
| bow | 0, 43, 100, 200 | the string; the engine goes evenly from one to the other |
| crossbow | 0, 100, 200 | the same |
| body armor | 0, 10 (77 meshes); 10, 20 (32); none (23) | time 10 is the shape for women, more for other skins by their morph key |
| quiver, bag of bolts | 0, 10 to 60 | fewer and fewer arrows |
| scabbard | 0, 10; or 1, 10, 20 | with the weapon, without it |
| shield | 0, 300 | on the back, on the arm |
| hand | 10, 20 | open or half closed, closed |
| glove | none in Native | |
| head | 10 to 280 | one for each of the 28 keys of the face; `skins.txt` names the time of each |
| hair (VC) | | cut for helmets that cover part of it, time 10 |
| prop | | what scripts choose with `prop_instance_deform_in_range` |

- In armors of the second kind the frame at 20 is the same as the plain mesh, so a man may wear either.
- Warhorn uses the frames of hands, map icons, women's armor, bowstrings, quivers, scabbards and carried shields.

## 4. Helmets and gloves

- An ordinary helmet has no bone weights and lies around the origin, in the axes of the head. The original stretches it to fit the head if it has the property for it.
- A helmet with bone weights stands where the head is, moves with the shoulders, needs the property for attaching to the skeleton and usually has another mesh for the inventory.
- Gloves are bent by frames, not by bones.

## 5. Which file wins

Folders of the module have the same names as the common ones: `Resource` (`CommonRes`), `Textures`, `Sounds`, `Music`, `languages`, `Data`, `SceneObj`.

- Always of the module: `module.ini`, `map.txt`, all `.txt` files, scenes.
- Resources, textures and sounds: as `module.ini` says ([module-ini.md](module-ini.md#resources)).
- Music: a track lies in the module if its flag says so.
- Translations, `main.bmp` and files in `Data`: those of the module if they exist, else the common ones.
- Hints are lines `hint_1|text` and so on in `hints.csv`; `num_hints` says how many.

## 6. Messages of the original

Useful when a module is tried in both engines. Where it matters, Warhorn has to survive the same.

| Message | Cause |
|---|---|
| `SCRIPT ERROR ON OPCODE n` | an operation got something that does not exist. See [scripting.md](scripting.md#6-errors) |
| `Unrecognized opcode n` | no such operation |
| `get_object failed for x` | a mesh, material or texture that does not exist, or is loaded too late |
| `Buffer.has_more_tokens()` | a `.txt` file is shorter than its counts say |
| `Unable to find map tree mesh x` | fewer trees than `module.ini` says |
| assertion about `skill_level` | a troop or skill that does not exist, or a skill above its limit |
| assertion about `num_sentences` | nobody in the conversation has anything to say |
| assertion about `rt_water` | a party was put on water or mountains |

## 7. The editor of the original

Not planned for Warhorn, but scenes were made with it. It paints textures and colors of the ground, changes its height, sets props, items, plants, entry points and passages, changes the AI mesh, and shows weathers without storing them. Its files are the `.sco` files. Objects can be scaled along each axis. AI meshes can be made automatically only outdoors, and work best with the largest cells.

## 8. Empty chapters

The guide has only links or nothing about: flags of materials, textures and meshes, shaders, bodies for collision, `flora_kinds`, `ground_specs`, `skyboxes`, the border of generated scenes, most text flags of presentations. Our [plan](../PLAN.md#3-formats) knows more about most of them.
