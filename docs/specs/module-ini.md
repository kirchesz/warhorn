# The keys of module.ini

[How to read the marks](README.md#how-sure-we-are). The values of Native and Diplomacy 4.litdum are **Verified**, the meanings are **Source** unless something else is said. "Ours" says whether Warhorn reads the key; "–" means that the file does not have it.

A key that is missing has a default in the original. The guide gives some defaults; for the others it only shows example values, so treat them as **Unknown**.

`VC` marks keys that came with Viking Conquest. Whether 1.174 knows all of them is not confirmed.

## Resources

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `load_resource` | many | many | a BRF file, looked for in `CommonRes` and in the module | yes |
| `load_mod_resource` | | many | the same, only in the module. Also written `load_module_resource` | yes |
| `load_resource_nofast` | – | – | no difference to `load_resource` | not needed |
| `scan_module_sounds` | 0 | 1 | use the folder `Sounds` of the module | yes |
| `scan_module_textures` | 1 | 1 | use the folder `Textures` of the module | no, we always look there |
| `use_case_insensitive_mesh_searches` | 0 | – | names of meshes ignore case | no |

## Levels and experience

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `player_xp_multiplier` | 2.0 | 2.0 | experience of the player for a defeated enemy | yes |
| `hero_xp_multiplier` | 2.0 | 2.0 | of companions | yes |
| `regulars_xp_multiplier` | 3.0 | 3.0 | of soldiers | yes |
| `attribute_points_per_level` | – | – | VC, usually 1 | yes |
| `skill_points_per_level` | – | – | VC, usually 1 | yes |
| `weapon_points_per_level` | – | – | VC, usually 10 | yes |
| `attribute_required_per_skill_level` | – | – | VC, usually 3 | yes |
| `level_boundary_multiplier` | – | – | VC, usually 1; experience for upgrades | yes, for upgrades; the table of levels stays |
| `hero_wounded_treshold` | 15 | 15 | least health of a hero to fight and to use party skills, in **points** (**Verified**, see [troops.md](troops.md#skills)) | yes |
| `player_wounded_treshold` | 5 | 5 | the same for the player | yes |
| `can_run_faster_with_skills` | 0 | **1** | stronger effect of agility and athletics, see [combat.md](combat.md#6-speed-of-people) | yes |
| `skill_leadership_bonus` | 3 | 3 | soldiers per level of leadership. In both modules a script decides | yes, where the module has no script |
| `skill_prisoner_management_bonus` | 5 | 5 | prisoners per level. The same | yes, where the module has no script |
| `base_companion_limit` | 20 | 20 | soldiers without leadership. The same | yes, where the module has no script |

## Damage and fighting

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `armor_soak_factor_against_cut` / `pierce` / `blunt` | 0.8 / 0.65 / 0.5 | the same | part of the armor that is subtracted | yes |
| `armor_reduction_factor_against_cut` / `pierce` / `blunt` | 1.0 / 0.5 / 0.75 | the same | part that weakens the rest | yes |
| `extra_penetration_factor_soak`, `…_reduction` | 1.0, 1.0 | the same | further factors for weapons with that property | yes |
| `shield_penetration_offset`, `…_factor` | 30.0, 3.0 | the same | when missiles go through shields | yes |
| `crush_through_treshold` | 2.4 | 2.4 | when a block is broken, [law](combat.md#crushing-through-a-block) | yes |
| `melee_damage_speed_power` | 2.0 | 2.0 | how damage grows with speed, limited to 1 to 2 ([rule](combat.md#12-speed)) | yes |
| `missile_damage_speed_power` | 1.9 | 1.9 | the same for missiles | yes |
| `air_friction_arrow` | 0.002 | 0.002 | drag of missiles | yes |
| `air_friction_bullet` | 0.002 | 0.002 | drag of bullets | no |
| `damage_interrupt_attack_threshold` | 3.0 | 3.0 | less damage does not break off a blow | yes |
| `damage_interrupt_attack_threshold_mp` | 1.0 | 1.0 | the same in multiplayer | no |
| `couched_lance_damage_multiplier` | 0.65 | 0.65 | couched lances | yes |
| `horse_charge_damage_multiplier` | 1.0 | 1.0 | horses that ride somebody down | yes |
| `fall_damage_multiplier` | 1.0 | 1.0 | falls | yes |
| `lance_pike_effect_speed` | 3.0 | 3.0 | speed from which a horse rears in front of a polearm | yes |
| `horses_rear_with_attack` | 1 | 1 | horses rear after a hard hit | yes |
| `horses_try_running_away` | 0 | 0 | riderless horses flee | yes |
| `timid_modifier_speed_bonus`, `meek_…` | – | – | speed of horses with these modifiers | yes |
| `disable_attack_while_jumping` | 0 | 0 | | yes, on foot |
| `ai_decide_direction_according_to_damage` | – | – | computer players prefer the stronger blow | no |
| `consider_weapon_length_for_weapon_quality` | – | – | VC, soldiers prefer long weapons when they choose | no |
| `apply_all_ammo_damage_modifiers` | – | – | VC, modifiers of ammunition count | no |
| `brace_rotation_limit` | – | – | how fast one may turn while bracing a pike, 0.012 rad | no |
| `restrict_attacks_more_in_multiplayer` | 0 | – | slower turning during thrusts and overhead blows: 11 instead of 16, unit **Unknown** | no |
| `no_friendly_fire_for_bots` | 0 | – | multiplayer | no |

## Battles and scenes

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `battle_size_min`, `battle_size_max` | – | 90, 450 | VC, limits of the option for the size of battles | yes; the maximum never lowers ours |
| `mission_object_prune_time` | 180 | – | seconds until things on the ground disappear, 0 never | yes, for arrows that stick |
| `can_use_scene_props_in_single_player` | 0 | 0 | the player can use props as in multiplayer | for the words beside a prop. Props with a use trigger can be used either way |
| `disable_moveable_flag_optimization` | 0 | 0 | every prop can be moved | no |
| `far_plane_distance` | – | – | how far one can see in scenes, usually 1250 | yes |
| `can_objects_make_sound` | 0 | 0 | props make sounds | no |
| `use_scene_unloading` | – | 1 | VC, frees memory after a scene | not needed |
| `sync_ragdoll_effects`, `sync_block_directions` | 0, – | 0, – | multiplayer | no |

## Controls and weapons

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `can_crouch` | 0 | – | crouching | no |
| `disable_zoom` | 0 | 0 | no zooming | no |
| `can_adjust_camera_distance` | 1 | 1 | plus and minus move the camera | yes |
| `can_reload_while_moving` | 0 | – | needs `use_crossbow_as_firearm` | no |
| `use_crossbow_as_firearm` | 0 | – | crossbows are loaded like muskets | no |
| `use_phased_reload` | 0 | 0 | reloading goes on after an interruption | no |
| `use_advanced_formation` | 0 | – | orders for ranks, fire on command and choice of weapons in the menu of orders | no |
| `shorter_pistol_aiming` | – | – | VC | no |
| `multiplayer_walk_enabled` | 0 | 0 | walking in multiplayer | no |

## The map

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `map_min_x`, `map_max_x` | −180, 180 | the same | nobody travels beyond. By the usual axes −x is west; the guide says east | yes |
| `map_min_y`, `map_max_y` | −145, 145 | the same | | yes |
| `map_max_distance` | 175.0 | 175.0 | how far the camera goes away, at most about 251 | yes |
| `map_min_elevation`, `map_max_elevation` | – | – | limits of the camera; also its angle | no, unit unknown |
| `map_tree_types`, `map_snow_…`, `map_steppe_…`, `map_desert_…` | 17, 3, 5, 4 | the same | number of trees of each kind | yes |
| `map_river_direction`, `map_river_speed_x`, `…_y` | 140, 0.01, −0.01 | the same | how rivers flow | the speeds only |
| `map_sea_direction`, `map_sea_speed_x`, `…_y`, `map_sea_wave_rotation` | −40, 0.02, −0.02, 300 | the same | waves | the speeds only |
| `time_multiplier` | 0.25 | 0.25 | an hour lasts 1 / this many seconds | yes |
| `seeing_range` | 6.5 | 6.5 | how far parties see | yes |
| `track_spotting_multiplier` | 0.8 | 0.8 | tracks; 0 none | no |
| `use_strict_pathfinding_for_ships` | – | 0 | VC, ships stay at sea | no |
| `auto_compute_party_radius` | – | – | VC, size of a party from its icon | no |
| `disable_disband_on_terrain_type` | – | – | a terrain on which parties cannot be disbanded | no |
| `show_faction_color` | 1 | 1 | names on the map have the color of the faction | yes |
| `show_party_ids_instead_of_names` | 0 | 0 | for modders; our console shows the numbers | no |

## Screens

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `has_tutorial`, `has_custom_battle`, `has_single_player`, `has_multiplayer` | 1, –, –, – | 1, –, –, 0 | buttons of the start menu | `has_tutorial` and `has_single_player` |
| `disable_food_slot` | 1 | 1 | no place for food in the inventory window | no, never there |
| `display_wp_firearms` and `…_one_handed`, `…_two_handed`, `…_polearms`, `…_archery`, `…_crossbows`, `…_throwing` | 0, the others – | the same | which proficiencies the character window shows | yes |
| `show_quest_notes` | 1 | 1 | notes in the window of quests | yes |
| `auto_create_note_indices` | 0 | 0 | looks for notes by itself | no |
| `num_hints` | 12 | 12 | number of hints while loading | no |
| `maximum_number_of_notification_messages` | – | 4 | VC, messages at the same time in a battle, usually 10 | yes, in battles |
| `disable_force_leaving_conversations` | – | – | Tab does not end conversations | no |
| `show_troop_upgrades_button` | – | – | VC | no |
| `limit_hair_colors` | 1 | 1 | hair is colored by the mesh; with 0 each color has its own material | no |
| `has_accessories_for_female` | 0 | 0 | another word for "beard" when a woman is created | no |

## Picture

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `has_forced_particles` | 0 | 1 | particles cannot be switched off by the player | no |
| `disable_high_hdr` | 0 | 0 | | no |
| `blood_multiplier` | – | – | VC, amount of blood | yes |
| `screenshot_format` | – | – | 0 jpg, 1 png, 2 bmp | no, png |
| `supports_directx_7`, `fix_gamma_on_dx7_operation_colors`, `use_bordered_shadow_sampler`, `add_set_neighbors_to_tangent_flag_to_shader` | 1, –, –, – | 0, –, –, – | for the shaders of the original | not needed |

## Versions, memory, logs

| Key | Native | Diplomacy | Meaning | Ours |
|---|---|---|---|---|
| `module_name` | Calradia | Diplomacy_4.litdum | | yes |
| `module_version`, `compatible_module_version`, `compatible_savegame_module_version`, `compatible_multiplayer_version_no`, `compatible_with_warband`, `operation_set_version`, `works_with_version_min`, `works_with_version_max` | 1170 for multiplayer, 1 for Warband | 1 for Warband, 1000 and 1011 | which versions fit | no |
| `dont_load_regular_troop_inventories` | 1 | 1 | saved games leave out what ordinary soldiers own | no |
| `reduce_texture_loader_memory_usage`, `use_texture_degration_cache` | 0, 0 | – | how textures are loaded | not needed |
| `give_performance_warnings`, `dont_supress_initial_warnings` | – | – | messages in the log | not needed |
| `starting_day`, `starting_month`, `starting_year`, `enable_quick_battles` | – | – | no effect any more | not needed |
