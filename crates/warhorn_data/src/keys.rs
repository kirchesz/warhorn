//! Which keys of `module.ini` Warhorn reads. `docs/specs/module-ini.md` says
//! what each of them means; the meanings are from a guide and not measured.

/// The keys that Warhorn reads.
const READ: &[&str] = &[
    "air_friction_arrow",
    "armor_reduction_factor_against_blunt",
    "armor_reduction_factor_against_cut",
    "armor_reduction_factor_against_pierce",
    "armor_soak_factor_against_blunt",
    "armor_soak_factor_against_cut",
    "armor_soak_factor_against_pierce",
    "attribute_points_per_level",
    "attribute_required_per_skill_level",
    "base_companion_limit",
    "battle_size_max",
    "battle_size_min",
    "blood_multiplier",
    "can_adjust_camera_distance",
    "can_run_faster_with_skills",
    "can_use_scene_props_in_single_player",
    "couched_lance_damage_multiplier",
    "crush_through_treshold",
    "damage_interrupt_attack_threshold",
    "disable_attack_while_jumping",
    "display_wp_archery",
    "display_wp_crossbows",
    "display_wp_firearms",
    "display_wp_one_handed",
    "display_wp_polearms",
    "display_wp_throwing",
    "display_wp_two_handed",
    "extra_penetration_factor_reduction",
    "extra_penetration_factor_soak",
    "fall_damage_multiplier",
    "far_plane_distance",
    "has_single_player",
    "has_tutorial",
    "hero_wounded_treshold",
    "hero_xp_multiplier",
    "horse_charge_damage_multiplier",
    "horses_rear_with_attack",
    "horses_try_running_away",
    "lance_pike_effect_speed",
    "level_boundary_multiplier",
    "load_mod_resource",
    "load_module_resource",
    "load_resource",
    "map_desert_tree_types",
    "map_max_distance",
    "map_max_x",
    "map_max_y",
    "map_min_x",
    "map_min_y",
    "map_river_speed_x",
    "map_river_speed_y",
    "map_sea_speed_x",
    "map_sea_speed_y",
    "map_snow_tree_types",
    "map_steppe_tree_types",
    "map_tree_types",
    "maximum_number_of_notification_messages",
    "meek_modifier_speed_bonus",
    "melee_damage_speed_power",
    "missile_damage_speed_power",
    "mission_object_prune_time",
    "module_name",
    "player_wounded_treshold",
    "player_xp_multiplier",
    "regulars_xp_multiplier",
    "scan_module_sounds",
    "seeing_range",
    "shield_penetration_factor",
    "shield_penetration_offset",
    "show_faction_color",
    "show_quest_notes",
    "skill_leadership_bonus",
    "skill_points_per_level",
    "skill_prisoner_management_bonus",
    "time_multiplier",
    "timid_modifier_speed_bonus",
    "weapon_points_per_level",
];

/// Keys that Warhorn leaves out, and why.
const LEFT_OUT: &[(&str, &str)] = &[
    (
        "ai_decide_direction_according_to_damage",
        "the choice of blows is not made so",
    ),
    ("air_friction_bullet", "there are no firearms"),
    (
        "apply_all_ammo_damage_modifiers",
        "modifiers of ammunition are not counted",
    ),
    ("auto_compute_party_radius", "parties have no radius"),
    ("auto_create_note_indices", "notes are not looked for"),
    ("brace_rotation_limit", "no bracing"),
    ("can_crouch", "no crouching"),
    ("can_objects_make_sound", "props do not sound"),
    ("can_reload_while_moving", "no firearms"),
    ("compatible_module_version", "versions are not compared"),
    ("compatible_multiplayer_version_no", "no multiplayer"),
    (
        "compatible_savegame_module_version",
        "versions are not compared",
    ),
    ("compatible_with_warband", "versions are not compared"),
    (
        "consider_weapon_length_for_weapon_quality",
        "soldiers do not choose by length",
    ),
    ("damage_interrupt_attack_threshold_mp", "no multiplayer"),
    (
        "disable_disband_on_terrain_type",
        "parties are not disbanded by terrain",
    ),
    (
        "disable_force_leaving_conversations",
        "Tab does not end conversations",
    ),
    ("disable_high_hdr", "the picture has no such switch"),
    (
        "disable_moveable_flag_optimization",
        "every prop that scripts move is moved already",
    ),
    ("disable_zoom", "there is no zoom"),
    (
        "dont_load_regular_troop_inventories",
        "saved games hold every inventory",
    ),
    ("has_accessories_for_female", "faces cannot be made"),
    ("has_custom_battle", "no window for custom battles"),
    ("has_forced_particles", "particles cannot be switched off"),
    ("has_multiplayer", "no multiplayer"),
    ("limit_hair_colors", "hair is colored by the mesh"),
    ("map_max_elevation", "its unit is unknown"),
    ("map_min_elevation", "its unit is unknown"),
    (
        "map_river_direction",
        "how it goes with the speeds is unknown",
    ),
    (
        "map_sea_direction",
        "how it goes with the speeds is unknown",
    ),
    ("map_sea_wave_rotation", "no waves"),
    ("module_version", "versions are not compared"),
    ("multiplayer_walk_enabled", "no multiplayer"),
    ("no_friendly_fire_for_bots", "no multiplayer"),
    ("num_hints", "nothing is shown while loading"),
    ("operation_set_version", "versions are not compared"),
    ("restrict_attacks_more_in_multiplayer", "no multiplayer"),
    ("screenshot_format", "pictures are PNG"),
    ("shorter_pistol_aiming", "no firearms"),
    (
        "show_party_ids_instead_of_names",
        "the console shows the numbers",
    ),
    ("show_troop_upgrades_button", "what it shows is unknown"),
    ("sync_block_directions", "no multiplayer"),
    ("sync_ragdoll_effects", "no multiplayer"),
    ("track_spotting_multiplier", "there are no tracks"),
    ("use_advanced_formation", "no ranks in the menu of orders"),
    (
        "use_case_insensitive_mesh_searches",
        "names of meshes are compared as written",
    ),
    ("use_crossbow_as_firearm", "crossbows reload as bows do"),
    ("use_phased_reload", "reloading is not divided"),
    ("use_strict_pathfinding_for_ships", "no ships"),
    ("works_with_version_max", "versions are not compared"),
    ("works_with_version_min", "versions are not compared"),
];

/// Keys that have nothing to do in Warhorn.
const NOT_NEEDED: &[&str] = &[
    "add_set_neighbors_to_tangent_flag_to_shader",
    "disable_food_slot",
    "dont_supress_initial_warnings",
    "enable_quick_battles",
    "fix_gamma_on_dx7_operation_colors",
    "give_performance_warnings",
    "load_resource_nofast",
    "reduce_texture_loader_memory_usage",
    "scan_module_textures",
    "starting_day",
    "starting_month",
    "starting_year",
    "supports_directx_7",
    "use_bordered_shadow_sampler",
    "use_scene_unloading",
    "use_texture_degration_cache",
];

/// What Warhorn does with a key, in a few words.
pub fn status(key: &str) -> String {
    if READ.contains(&key) {
        "read".to_owned()
    } else if NOT_NEEDED.contains(&key) {
        "not needed".to_owned()
    } else if let Some((_, why)) = LEFT_OUT.iter().find(|(k, _)| *k == key) {
        format!("not read: {why}")
    } else {
        "not known to Warhorn".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_in_one_list() {
        let mut all: Vec<&str> = (READ.iter().chain(NOT_NEEDED))
            .copied()
            .chain(LEFT_OUT.iter().map(|(key, _)| *key))
            .collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        assert_eq!(status("map_max_distance"), "read");
        assert_eq!(status("can_crouch"), "not read: no crouching");
        assert_eq!(status("disable_food_slot"), "not needed");
        assert_eq!(status("colour_of_the_sky"), "not known to Warhorn");
    }
}
