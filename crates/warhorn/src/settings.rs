//! What the player has chosen in the window with the options. It is kept in a
//! file of our own. Lines without an effect are shown, but cannot be changed.

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use bevy::camera::Hdr;
use bevy::light::DirectionalLightShadowMap;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::view::ColorGrading;
use bevy::window::{Monitor, PresentMode, PrimaryWindow};
use warhorn_audio::Volume;
use warhorn_data::Module;
use warhorn_mission::fight::Fight;
use warhorn_mission::plants::GrassDensity;
use warhorn_render::detail::Detail;
use warhorn_ui::{Knob, PAGES, Setting, Sheet, Turn};
use warhorn_vfs::{ENGINE_NAME, GameDir, OutputDir};

/// The name of the file.
const FILE: &str = "settings.txt";

/// Everything that is kept. The order is that of [`LINES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    Music,
    Sound,
    Mouse,
    InvertMouse,
    Block,
    Attack,
    Lance,
    DamageToPlayer,
    DamageToFriends,
    CombatAi,
    CampaignAi,
    CombatSpeed,
    BattleSize,
    TurnWithHorse,
    ShowAttack,
    ShowReticle,
    ShowBanners,
    ReportDamage,
    ReportShots,
    RenderMethod,
    Resolution,
    Antialiasing,
    Gamma,
    Shadows,
    Textures,
    Shaders,
    Hdr,
    AutoExposure,
    DepthEffects,
    Instancing,
    Grass,
    PlantShadows,
    Trees,
    Characters,
    Vsync,
}

/// The key of a text and the usual words.
type Word = (&'static str, &'static str);

/// What stands beside a slider.
#[derive(Debug, Clone, Copy)]
enum Note {
    Nothing,
    Percent,
    Number,
    /// A word for the usual place.
    Default,
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    /// From one number to another.
    Slider(i64, i64, Note),
    Check,
    Pick(&'static [Word]),
    /// Something that is asked from the computer.
    Method,
    Sizes,
}

struct Line {
    id: Id,
    /// The name in the file.
    name: &'static str,
    word: Word,
    kind: Kind,
    usual: i64,
    works: bool,
    apart: bool,
}

const fn line(id: Id, name: &'static str, word: Word, kind: Kind, usual: i64) -> Line {
    Line {
        id,
        name,
        word,
        kind,
        usual,
        works: true,
        apart: false,
    }
}

impl Line {
    /// Shown, but without an effect in this engine.
    const fn idle(self) -> Self {
        Self {
            works: false,
            ..self
        }
    }

    const fn apart(self) -> Self {
        Self {
            apart: true,
            ..self
        }
    }
}

const PARTS: Kind = Kind::Slider(0, 100, Note::Nothing);
const SKILLS: Kind = Kind::Pick(&[
    ("ui_good", "Good"),
    ("ui_average", "Average"),
    ("ui_poor", "Poor"),
]);
const LEVELS: Kind = Kind::Pick(&[
    ("ui_low", "Low"),
    ("ui_medium", "Medium"),
    ("ui_high", "High"),
]);

/// The lines of the first two pages. The numbers of the values that scripts can
/// ask for are those of the original.
const LINES: [Line; 35] = [
    line(
        Id::Music,
        "music",
        ("ui_music_volume", "Music Volume:"),
        PARTS,
        100,
    ),
    line(
        Id::Sound,
        "sound",
        ("ui_sound_volume", "Sound Volume:"),
        PARTS,
        100,
    ),
    line(
        Id::Mouse,
        "mouse",
        ("ui_mouse_sensitivity", "Mouse Sensitivity:"),
        PARTS,
        50,
    ),
    line(
        Id::InvertMouse,
        "invert_mouse",
        ("ui_invert_mouse_y_axis", "Invert Mouse Y Axis"),
        Kind::Check,
        0,
    ),
    line(
        Id::Block,
        "block",
        ("ui_control_block_direction", "Control Block Direction:"),
        Kind::Pick(&[
            ("ui_automatic_recommended", "Automatic"),
            ("ui_by_mouse_movement", "By mouse movement"),
            ("ui_by_inverse_mouse_movement", "By inverse mouse movement"),
            ("ui_by_keyboard", "By movement keys"),
        ]),
        0,
    ),
    line(
        Id::Attack,
        "attack",
        ("ui_control_attack_direction", "Control Attack Direction:"),
        Kind::Pick(&[
            (
                "ui_by_relative_enemy_position",
                "By relative enemy position",
            ),
            ("ui_by_mouse_movement", "By mouse movement"),
            ("ui_by_inverse_mouse_movement", "By inverse mouse movement"),
            ("ui_by_keyboard", "By movement keys"),
        ]),
        1,
    ),
    line(
        Id::Lance,
        "lance",
        ("ui_lance_control", "Lance Control:"),
        Kind::Pick(&[("ui_automatic_recommended", "Automatic")]),
        0,
    )
    .idle(),
    line(
        Id::DamageToPlayer,
        "damage_to_player",
        ("ui_damage_to_player", "Damage to Player:"),
        Kind::Pick(&[
            ("ui_reduced_to_1_over_4_easiest", "Reduced to 1/4 (Easiest)"),
            ("ui_reduced_to_1_over_2_easy", "Reduced to 1/2 (Easy)"),
            ("ui_normal", "Normal"),
        ]),
        2,
    ),
    line(
        Id::DamageToFriends,
        "damage_to_friends",
        ("ui_damage_to_friends", "Damage to Friends:"),
        Kind::Pick(&[
            ("ui_reduced_to_1_over_2_easiest", "Reduced to 1/2 (Easiest)"),
            ("ui_reduced_to_3_over_4_easy", "Reduced to 3/4 (Easy)"),
            ("ui_normal", "Normal"),
        ]),
        2,
    ),
    line(
        Id::CombatAi,
        "combat_ai",
        ("ui_combat_ai", "Combat AI:"),
        SKILLS,
        0,
    ),
    line(
        Id::CampaignAi,
        "campaign_ai",
        ("ui_campaign_ai", "Campaign AI:"),
        SKILLS,
        0,
    ),
    line(
        Id::CombatSpeed,
        "combat_speed",
        ("ui_combat_speed", "Combat Speed:"),
        Kind::Pick(&[
            ("ui_combat_speed_slowest", "Slowest"),
            ("ui_combat_speed_slower", "Slower"),
            ("ui_combat_speed_normal", "Normal"),
            ("ui_combat_speed_faster", "Faster"),
            ("ui_combat_speed_fastest", "Fastest"),
        ]),
        2,
    ),
    line(
        Id::BattleSize,
        "battle_size",
        ("ui_battle_size", "Battle Size:"),
        Kind::Slider(30, 150, Note::Number),
        150,
    ),
    line(
        Id::TurnWithHorse,
        "turn_with_horse",
        (
            "ui_turn_camera_with_horse",
            "Turn Camera with Horse in First Person:",
        ),
        Kind::Pick(&[
            ("ui_turn_never", "Never"),
            ("ui_turn_ranged_only", "Ranged only"),
            ("ui_turn_melee_only", "Melee only"),
            ("ui_turn_always", "Always"),
        ]),
        2,
    ),
    line(
        Id::ShowAttack,
        "show_attack_direction",
        ("ui_show_attack_direction", "Show Attack Direction"),
        Kind::Check,
        0,
    ),
    line(
        Id::ShowReticle,
        "show_reticle",
        ("ui_show_targeting_reticule", "Show Targeting Reticle"),
        Kind::Check,
        1,
    ),
    line(
        Id::ShowBanners,
        "show_banners",
        (
            "ui_show_names_of_friendly_troops",
            "Show Banners on Friendly Troops",
        ),
        Kind::Check,
        0,
    )
    .idle(),
    line(
        Id::ReportDamage,
        "report_damage",
        ("ui_report_damage", "Report Damage"),
        Kind::Check,
        1,
    ),
    line(
        Id::ReportShots,
        "report_shot_difficulty",
        ("ui_report_shot_difficulty", "Report Shot Difficulty"),
        Kind::Check,
        1,
    ),
    line(
        Id::RenderMethod,
        "",
        ("ui_enable_vertex_shaders", "Render Method:"),
        Kind::Method,
        0,
    )
    .idle(),
    line(
        Id::Resolution,
        "window_size",
        ("ui_screen_size", "Screen Resolution:"),
        Kind::Sizes,
        0,
    ),
    line(
        Id::Antialiasing,
        "antialiasing",
        ("ui_antialiasing2", "Antialiasing:"),
        Kind::Pick(&[("ui_none", "None"), ("", "4x")]),
        1,
    ),
    line(
        Id::Gamma,
        "gamma",
        ("ui_gamma", "Monitor Gamma:"),
        Kind::Slider(0, 100, Note::Default),
        70,
    ),
    line(
        Id::Shadows,
        "shadows",
        ("ui_shadow_quality", "Shadow Quality:"),
        Kind::Pick(&[
            ("ui_none", "None"),
            ("ui_low", "Low"),
            ("ui_medium", "Medium"),
            ("ui_high", "High"),
        ]),
        2,
    ),
    line(
        Id::Textures,
        "",
        ("ui_texture_detail", "Texture Detail:"),
        Kind::Slider(0, 100, Note::Percent),
        100,
    )
    .idle(),
    line(
        Id::Shaders,
        "",
        ("ui_shader_quality", "Shader Quality:"),
        LEVELS,
        2,
    )
    .idle()
    .apart(),
    line(
        Id::Hdr,
        "hdr",
        ("ui_hdr_mode", "HDR Mode:"),
        Kind::Pick(&[("ui_off", "Off"), ("ui_on", "On")]),
        1,
    ),
    line(
        Id::AutoExposure,
        "",
        ("ui_autoexpore", "Auto-exposure"),
        Kind::Check,
        0,
    )
    .idle(),
    line(
        Id::DepthEffects,
        "",
        ("ui_use_depth_effects", "Use Depth Effects"),
        Kind::Check,
        0,
    )
    .idle(),
    line(
        Id::Instancing,
        "",
        ("ui_use_instancing", "Use Instancing"),
        Kind::Check,
        1,
    )
    .idle(),
    line(
        Id::Grass,
        "grass",
        ("ui_grass_density", "Grass Density:"),
        Kind::Slider(0, 100, Note::Percent),
        100,
    )
    .apart(),
    line(
        Id::PlantShadows,
        "",
        (
            "ui_realistic_shadows_on_plants",
            "Realistic Shadows on Plants:",
        ),
        Kind::Pick(&[("ui_full", "Full")]),
        0,
    )
    .idle(),
    line(
        Id::Trees,
        "",
        ("ui_flora_lod_detail", "Tree Detail:"),
        LEVELS,
        2,
    )
    .idle(),
    line(
        Id::Characters,
        "character_detail",
        ("ui_character_detail", "Character Detail:"),
        Kind::Slider(0, 100, Note::Percent),
        50,
    ),
    line(
        Id::Vsync,
        "vsync",
        ("ui_force_vsync", "Force Vertical Sync."),
        Kind::Check,
        1,
    ),
];
/// The line that the second page begins with.
const VIDEO: usize = Id::RenderMethod as usize;

/// What the keys do. They cannot be changed yet.
const KEYS: [(Word, &str); 26] = [
    (("ui_move_forward", "Move Forward"), "W"),
    (("ui_move_backward", "Move Backward"), "S"),
    (("ui_move_left", "Move Left"), "A"),
    (("ui_move_right", "Move Right"), "D"),
    (("ui_jump", "Jump"), "Space"),
    (("ui_action", "Action"), "F"),
    (("ui_attack", "Attack"), "Left mouse button"),
    (("ui_defend", "Defend"), "Right mouse button"),
    (("ui_equip_next_weapon", "Equip Next Weapon"), "Mouse wheel"),
    (
        ("ui_toggle_first_person_view", "Toggle First Person View"),
        "R",
    ),
    (("ui_camera_distance", "Camera Distance"), "+ and -"),
    (
        ("ui_leave_location_retreat", "Leave Location/Retreat"),
        "Tab",
    ),
    (("ui_view_orders", "View Orders"), "Backspace"),
    (("ui_order_1", "Select Order 1"), "F1"),
    (("ui_order_2", "Select Order 2"), "F2"),
    (("ui_order_3", "Select Order 3"), "F3"),
    (("ui_order_4", "Select Order 4"), "F4"),
    (("ui_order_5", "Select Order 5"), "F5"),
    (("ui_order_6", "Select Order 6"), "F6"),
    (("ui_everyone", "Everyone"), "0"),
    (("ui_infantry", "Infantry"), "1"),
    (("ui_archers", "Archers"), "2"),
    (("ui_cavalry", "Cavalry"), "3"),
    (("ui_inventory_window", "Inventory Window"), "I"),
    (("ui_party_window", "Party Window"), "P"),
    (("ui_character_window", "Character Window"), "C"),
];

/// Sizes of a window, as far as the display has room for them.
const SIZES: [[u32; 2]; 9] = [
    [1024, 768],
    [1280, 720],
    [1280, 960],
    [1366, 768],
    [1600, 900],
    [1600, 1200],
    [1920, 1080],
    [2560, 1440],
    [3840, 2160],
];
const SIZE_UNIT: i64 = 100_000;

/// What only the computer knows.
#[derive(Debug, Clone, Default)]
pub struct Machinery {
    /// What the pictures are drawn with.
    pub method: String,
    pub window: UVec2,
    pub display: UVec2,
}

#[derive(Resource, Debug, Clone)]
pub struct Settings {
    values: [i64; LINES.len()],
    /// Where they are kept, if they are.
    folder: Option<PathBuf>,
    /// The least and the most of the size of battles in this module.
    battle_sizes: [i64; 2],
}

/// The size of battles of the option, where a module says nothing.
const BATTLE_SIZES: [i64; 2] = [30, 150];
/// What is kept of the size of battles, whatever the module allows.
const MOST_FIGHTERS: i64 = 10_000;

impl Default for Settings {
    fn default() -> Self {
        Self {
            values: LINES.each_ref().map(|l| l.usual),
            folder: None,
            battle_sizes: BATTLE_SIZES,
        }
    }
}

/// The folder of this engine among those of the other programs of the user.
pub fn own_folder() -> Result<PathBuf, String> {
    let known = [
        ("APPDATA", ""),
        ("XDG_DATA_HOME", ""),
        ("HOME", ".local/share"),
    ];
    let found = known.iter().find_map(|(name, rest)| {
        let base = env::var_os(name).filter(|v| !v.is_empty())?;
        Some(Path::new(&base).join(rest).join(ENGINE_NAME))
    });
    found.ok_or_else(|| "there is no folder for saved games; use --saves".to_owned())
}

impl Line {
    /// The nearest value that the line can have.
    fn fitting(&self, value: i64) -> i64 {
        match self.kind {
            Kind::Slider(from, to, _) => value.clamp(from, to),
            Kind::Check => i64::from(value != 0),
            Kind::Pick(words) => value.clamp(0, words.len() as i64 - 1),
            Kind::Method => 0,
            Kind::Sizes => value.max(0),
        }
    }
}

impl Settings {
    /// Reads the file. It is beside the saved games, if a folder was chosen for
    /// those. Without the file, or for what it does not say, the usual values
    /// are taken.
    pub fn open(game: &GameDir, chosen: Option<&Path>) -> Result<Self, Box<dyn Error>> {
        let folder = match chosen {
            Some(path) => path.to_owned(),
            None => own_folder()?,
        };
        let folder = OutputDir::create(game, &folder)?;
        let mut settings = Self {
            folder: Some(folder.root().to_owned()),
            ..Self::default()
        };
        if let Ok(text) = fs::read_to_string(folder.root().join(FILE)) {
            settings.read(&text);
        }
        Ok(settings)
    }

    fn read(&mut self, text: &str) {
        for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let line = LINES.iter().find(|l| l.works && l.name == name.trim());
            if let (Some(line), Ok(value)) = (line, value.trim().parse()) {
                self.values[line.id as usize] = self.kept(line, value);
            }
        }
    }

    fn write(&self) -> String {
        let kept = LINES.iter().filter(|l| l.works);
        kept.map(|l| format!("{} = {}\n", l.name, self.values[l.id as usize]))
            .collect()
    }

    /// What is stored for a line. The size of battles keeps what another
    /// module has allowed.
    fn kept(&self, line: &Line, value: i64) -> i64 {
        match line.id {
            Id::BattleSize => value.clamp(1, MOST_FIGHTERS),
            _ => line.fitting(value),
        }
    }

    /// `battle_size_min` and `battle_size_max` of a module move the ends of
    /// the option. A module never lowers the most that can be chosen here.
    pub fn limit_battle_size(&mut self, module: &Module) {
        let named = |key: &str| {
            let value = module.ini.number(key);
            value.map(|v| (v as i64).clamp(1, MOST_FIGHTERS))
        };
        let [least, most] = BATTLE_SIZES;
        let most = named("battle_size_max").map_or(most, |v| v.max(most));
        let least = named("battle_size_min").map_or(least, |v| v.min(most));
        self.battle_sizes = [least, most];
    }

    /// The ends of a slider.
    fn ends(&self, line: &Line, from: i64, to: i64) -> [i64; 2] {
        match line.id {
            Id::BattleSize => self.battle_sizes,
            _ => [from, to],
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(folder) = &self.folder else {
            return Ok(());
        };
        // A new file first, so that a crash does not spoil the old one.
        let new = folder.join(format!("{FILE}.new"));
        fs::write(&new, self.write())
            .and_then(|()| fs::rename(&new, folder.join(FILE)))
            .map_err(|e| format!("{}: {e}", folder.display()))
    }

    pub fn get(&self, id: Id) -> i64 {
        let value = self.values[id as usize];
        match id {
            Id::BattleSize => {
                let [least, most] = self.battle_sizes;
                value.clamp(least, most)
            }
            _ => value,
        }
    }

    pub fn has(&self, id: Id) -> bool {
        self.get(id) != 0
    }

    pub fn set(&mut self, id: Id, value: i64) {
        self.values[id as usize] = self.kept(&LINES[id as usize], value);
    }

    /// The options that do something: their names in the file and values.
    pub fn all(&self) -> impl Iterator<Item = (&'static str, i64)> {
        let kept = LINES.iter().filter(|l| l.works);
        kept.map(|l| (l.name, self.get(l.id)))
    }

    pub fn set_by_name(&mut self, name: &str, value: i64) -> Result<(), String> {
        let line = LINES.iter().find(|l| l.works && l.name == name);
        let line = line.ok_or_else(|| format!("there is no option {name:?}"))?;
        self.set(line.id, value);
        Ok(())
    }

    /// From 0 to 1.
    fn part(&self, id: Id) -> f32 {
        self.get(id) as f32 / 100.0
    }

    /// How much farther than usual the mouse turns the head. An estimate.
    pub fn mouse(&self) -> Vec2 {
        let speed = 4.0f32.powf(self.part(Id::Mouse) * 2.0 - 1.0);
        let up = if self.has(Id::InvertMouse) { -1.0 } else { 1.0 };
        Vec2::new(speed, speed * up)
    }

    /// The part of the damage that the player takes, and that of the friends.
    pub fn damage(&self) -> [f32; 2] {
        let parts = |id, parts: [f32; 3]| parts[self.get(id) as usize];
        [
            parts(Id::DamageToPlayer, [0.25, 0.5, 1.0]),
            parts(Id::DamageToFriends, [0.5, 0.75, 1.0]),
        ]
    }

    /// How well everyone fights who is not the player. An estimate.
    pub fn cleverness(&self) -> f32 {
        [1.0, 0.7, 0.4][self.get(Id::CombatAi) as usize]
    }

    /// The window that the player has chosen.
    pub fn window_size(&self) -> Option<UVec2> {
        let value = self.get(Id::Resolution);
        let size = [value / SIZE_UNIT, value % SIZE_UNIT];
        (size.iter().all(|v| (320..=16_384).contains(v)))
            .then(|| UVec2::new(size[0] as u32, size[1] as u32))
    }

    /// The options of a page that scripts can ask for, in the order of their
    /// commands.
    pub fn for_scripts(&self) -> [i64; SCRIPTED.len()] {
        SCRIPTED.map(|id| self.get(id))
    }

    /// Changes a line of a page.
    pub fn turn(&mut self, page: usize, at: usize, turn: Turn, machinery: &Machinery) {
        let Some(line) = lines(page).get(at).filter(|l| l.works) else {
            return;
        };
        let value = self.get(line.id);
        let step = if turn == Turn::Less { -1 } else { 1 };
        let value = match (line.kind, turn) {
            (Kind::Slider(from, to, _), Turn::To(part)) => {
                let [from, to] = self.ends(line, from, to);
                from + ((to - from) as f32 * f32::from(part) / 100.0).round() as i64
            }
            (Kind::Slider(..), _) => value + step,
            (Kind::Check, _) => i64::from(value == 0),
            (Kind::Pick(words), _) => (value + step).rem_euclid(words.len() as i64),
            (Kind::Method, _) => value,
            (Kind::Sizes, _) => {
                let room = machinery.display;
                let fits = |s: &&[u32; 2]| room == UVec2::ZERO || s[0] <= room.x && s[1] <= room.y;
                let sizes: Vec<[u32; 2]> = SIZES.iter().filter(fits).copied().collect();
                let now = sizes
                    .iter()
                    .position(|s| UVec2::from(*s) == machinery.window);
                let next = now.map_or(0, |n| (n + 1) % sizes.len().max(1));
                let Some([w, h]) = sizes.get(next) else {
                    return;
                };
                i64::from(*w) * SIZE_UNIT + i64::from(*h)
            }
        };
        self.set(line.id, value);
    }

    /// A page of the window.
    pub fn sheet(&self, module: &Module, page: usize, top: usize, machinery: &Machinery) -> Sheet {
        let words = |(key, usual): Word| {
            let found = module.interface.get(key).map(|t| t.trim().to_owned());
            found.unwrap_or_else(|| usual.to_owned())
        };
        let mut settings: Vec<Setting> = (lines(page).iter())
            .map(|line| Setting {
                name: words(line.word),
                knob: self.knob(line, &words, machinery),
                works: line.works,
                apart: line.apart,
            })
            .collect();
        if page == PAGES.len() - 1 {
            settings.extend(KEYS.iter().map(|(word, key)| Setting {
                name: words(*word),
                knob: Knob::Words((*key).to_owned()),
                works: true,
                apart: false,
            }));
        }
        let aside = (page == 1).then(|| {
            let custom = words(("ui_custom", "Custom"));
            [words(("ui_overall_quality", "Overall Quality")), custom]
        });
        let mut sheet = Sheet {
            page,
            top,
            settings,
            aside,
        };
        sheet.top = top.min(sheet.most());
        sheet
    }

    fn knob(&self, line: &Line, words: &impl Fn(Word) -> String, machinery: &Machinery) -> Knob {
        let value = self.get(line.id);
        match line.kind {
            Kind::Slider(from, to, note) => {
                let note = match note {
                    Note::Percent => format!("{value}%"),
                    Note::Number => value.to_string(),
                    Note::Default if value == line.usual => words(("ui_default", "Default")),
                    Note::Default | Note::Nothing => String::new(),
                };
                let [from, to] = self.ends(line, from, to);
                Knob::Slider((value - from) as f32 / (to - from).max(1) as f32, note)
            }
            Kind::Check => Knob::Check(value != 0),
            Kind::Pick(list) => {
                let text = words(list[value as usize]);
                if line.id == Id::TurnWithHorse {
                    Knob::List(text)
                } else {
                    Knob::Pick(text)
                }
            }
            Kind::Method => {
                let change = words(("ui_change", "Change"));
                Knob::Fixed(machinery.method.clone(), change)
            }
            Kind::Sizes => {
                let size = machinery.window;
                Knob::List(format!("{}x{}", size.x, size.y))
            }
        }
    }
}

/// What scripts can ask for and change, in the order of their commands.
pub const SCRIPTED: [Id; 6] = [
    Id::DamageToPlayer,
    Id::DamageToFriends,
    Id::CombatAi,
    Id::CampaignAi,
    Id::CombatSpeed,
    Id::BattleSize,
];

fn lines(page: usize) -> &'static [Line] {
    match page {
        0 => &LINES[..VIDEO],
        1 => &LINES[VIDEO..],
        _ => &[],
    }
}

/// How loud everything is that the command line lets through.
#[derive(Resource)]
pub struct Loudness(pub Volume);

/// Lets the settings have their effect.
pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Settings>()
            .init_resource::<GrassDensity>()
            .init_resource::<Detail>()
            .add_systems(
                Update,
                (
                    (sound, window, shadows).run_if(resource_changed::<Settings>),
                    cameras,
                    lights,
                    favors,
                ),
            )
            .add_systems(Last, keep);
    }
}

/// Writes the file a moment after the last change.
fn keep(
    settings: Res<Settings>,
    time: Res<Time<Real>>,
    mut exits: MessageReader<AppExit>,
    mut left: Local<Option<f32>>,
) {
    const PAUSE: f32 = 0.5;
    if settings.is_changed() && !settings.is_added() {
        *left = Some(PAUSE);
    }
    let Some(seconds) = &mut *left else { return };
    *seconds -= time.delta_secs();
    if *seconds < 0.0 || exits.read().next().is_some() {
        *left = None;
        if let Err(error) = settings.save() {
            println!("error: the settings were not saved: {error}");
        }
    }
}

fn sound(
    settings: Res<Settings>,
    loudness: Option<Res<Loudness>>,
    volume: Option<ResMut<Volume>>,
    mut grass: ResMut<GrassDensity>,
    mut detail: ResMut<Detail>,
) {
    if let (Some(all), Some(mut volume)) = (loudness, volume) {
        volume.sounds = all.0.sounds * settings.part(Id::Sound);
        volume.music = all.0.music * settings.part(Id::Music);
    }
    grass.set_if_neq(GrassDensity(settings.part(Id::Grass)));
    // The console may have changed how far detail reaches, which stays.
    let character = settings.part(Id::Characters);
    if detail.character != character {
        detail.character = character;
    }
}

fn window(
    settings: Res<Settings>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut before: Local<Option<[i64; 2]>>,
) {
    let now = [Id::Resolution, Id::Vsync].map(|id| settings.get(id));
    let Some(before) = before.replace(now) else {
        // The window has just been opened as it should be.
        if now[1] == 0 {
            window.present_mode = PresentMode::AutoNoVsync;
        }
        return;
    };
    if before[1] != now[1] {
        window.present_mode = match now[1] {
            0 => PresentMode::AutoNoVsync,
            _ => PresentMode::AutoVsync,
        };
    }
    if before[0] != now[0]
        && let Some(size) = settings.window_size()
    {
        // The middle stays where it was.
        if let WindowPosition::At(corner) = window.position {
            let more = size.as_ivec2() - window.physical_size().as_ivec2();
            window.position = WindowPosition::At(corner - more / 2);
        }
        (window.resolution).set_physical_resolution(size.x, size.y);
    }
}

fn shadows(settings: Res<Settings>, map: Option<ResMut<DirectionalLightShadowMap>>) {
    // Without a window there is nothing to draw.
    let Some(mut map) = map else { return };
    let size = [2048, 1024, 2048, 4096][settings.get(Id::Shadows) as usize];
    if map.size != size {
        map.size = size;
    }
}

/// A light that would throw shadows.
#[derive(Component)]
struct Shaded;

fn lights(
    mut commands: Commands,
    settings: Res<Settings>,
    mut lights: Query<(Entity, &mut DirectionalLight, Has<Shaded>)>,
) {
    let on = settings.has(Id::Shadows);
    for (entity, mut light, shaded) in &mut lights {
        if !on && light.shadow_maps_enabled {
            light.shadow_maps_enabled = false;
            commands.entity(entity).insert(Shaded);
        } else if on && shaded {
            light.shadow_maps_enabled = true;
            commands.entity(entity).remove::<Shaded>();
        }
    }
}

type Seen<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, Camera3d>,
        &'static mut Msaa,
        &'static mut ColorGrading,
        Has<Bloom>,
    ),
>;

fn cameras(mut commands: Commands, settings: Res<Settings>, mut cameras: Seen) {
    let changed = settings.is_changed();
    let wanted = if settings.has(Id::Antialiasing) {
        Msaa::Sample4
    } else {
        Msaa::Off
    };
    // Above the usual place it becomes lighter.
    let light = settings.get(Id::Gamma) - LINES[Id::Gamma as usize].usual;
    let gamma = 2.0f32.powf(light as f32 / 60.0);
    for (entity, camera, mut msaa, mut grading, blooms) in &mut cameras {
        // Every scene brings its own glow.
        if blooms && !settings.has(Id::Hdr) {
            commands.entity(entity).remove::<(Bloom, Hdr)>();
        }
        if !changed && !camera.is_added() {
            continue;
        }
        msaa.set_if_neq(wanted);
        if grading.midtones.gamma != gamma {
            grading.shadows.gamma = gamma;
            grading.midtones.gamma = gamma;
            grading.highlights.gamma = gamma;
        }
    }
}

fn favors(settings: Res<Settings>, fight: Option<ResMut<Fight>>) {
    let Some(mut fight) = fight else { return };
    let [player, friends] = settings.damage();
    let favors = warhorn_mission::battle::Favors {
        who: fight.player,
        player,
        friends,
        skill: settings.cleverness(),
        combat_speed: settings.get(Id::CombatSpeed),
    };
    if fight.battle.favors != favors {
        fight.battle.favors = favors;
    }
}

/// What the window shows about this computer.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Computer<'w, 's> {
    adapter: Option<Res<'w, RenderAdapterInfo>>,
    window: Query<
        'w,
        's,
        (&'static Window, Option<&'static bevy::window::OnMonitor>),
        With<PrimaryWindow>,
    >,
    monitors: Query<'w, 's, &'static Monitor>,
}

impl Computer<'_, '_> {
    pub fn describe(&self) -> Machinery {
        let method =
            (self.adapter.as_ref()).map_or_else(String::new, |a| format!("{:?}", a.backend));
        let found = self.window.iter().next();
        let window = found.map_or(UVec2::ZERO, |(w, _)| w.physical_size());
        let display = found
            .and_then(|(_, on)| self.monitors.get(on?.0).ok())
            .map_or(UVec2::ZERO, Monitor::physical_size);
        Machinery {
            method,
            window,
            display,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_stand_in_the_order_of_their_names() {
        for (at, line) in LINES.iter().enumerate() {
            assert_eq!(line.id as usize, at, "{}", line.name);
            assert_eq!(line.fitting(line.usual), line.usual, "{}", line.name);
            assert_eq!(line.name.is_empty(), !line.works && line.name.is_empty());
            assert!(!line.works || !line.name.is_empty());
        }
    }

    #[test]
    fn settings_survive_the_file() {
        let mut settings = Settings::default();
        settings.set(Id::Music, 20);
        settings.set(Id::InvertMouse, 1);
        settings.set(Id::CombatSpeed, 99);
        assert_eq!(settings.get(Id::CombatSpeed), 4);
        let mut other = Settings::default();
        other.read(&settings.write());
        assert_eq!(other.values, settings.values);
        // Nonsense changes nothing.
        other.read("music = loud\nsize\nwindow_size = -4\nunknown = 3");
        assert_eq!(other.values, settings.values);
    }

    #[test]
    fn module_ini_moves_the_ends_of_the_battle_size() {
        let module = |text: &str| Module {
            ini: warhorn_formats::ini::ModuleIni::parse(text),
            ..Module::default()
        };
        let mut settings = Settings::default();
        settings.limit_battle_size(&module("battle_size_min = 90\nbattle_size_max = 450"));
        assert_eq!(settings.get(Id::BattleSize), 150);
        settings.set(Id::BattleSize, 400);
        assert_eq!(settings.get(Id::BattleSize), 400);
        settings.set(Id::BattleSize, 10);
        assert_eq!(settings.get(Id::BattleSize), 90);
        settings.set(Id::BattleSize, 400);
        // Another module shows its own limit and forgets nothing.
        let mut other = Settings::default();
        other.read(&settings.write());
        assert_eq!(other.get(Id::BattleSize), 150);
        assert!(other.write().contains("battle_size = 400"));
        // A module never lowers the most.
        other.limit_battle_size(&module("battle_size_max = 100"));
        assert_eq!(other.get(Id::BattleSize), 150);
        other.limit_battle_size(&module("battle_size_min = 500"));
        assert_eq!(other.get(Id::BattleSize), 150);
    }

    #[test]
    fn lines_can_be_turned() {
        let mut settings = Settings::default();
        let machinery = Machinery {
            window: UVec2::new(1280, 960),
            display: UVec2::new(1920, 1080),
            ..Machinery::default()
        };
        let mut turn = |page, id: Id, how| {
            let at = id as usize - if page == 1 { VIDEO } else { 0 };
            settings.turn(page, at, how, &machinery);
            settings.get(id)
        };
        assert_eq!(turn(0, Id::BattleSize, Turn::To(50)), 90);
        assert_eq!(turn(0, Id::DamageToPlayer, Turn::More), 0);
        assert_eq!(turn(0, Id::DamageToPlayer, Turn::Less), 2);
        assert_eq!(turn(0, Id::ShowReticle, Turn::More), 0);
        // It has no effect, so it stays.
        assert_eq!(turn(1, Id::Trees, Turn::More), 2);
        assert_eq!(turn(1, Id::Resolution, Turn::More), 1366 * SIZE_UNIT + 768);
        assert_eq!(settings.window_size(), Some(UVec2::new(1366, 768)));
    }

    #[test]
    fn the_usual_settings_change_nothing() {
        let settings = Settings::default();
        assert_eq!(settings.mouse(), Vec2::ONE);
        assert_eq!(settings.damage(), [1.0; 2]);
        assert_eq!(settings.cleverness(), 1.0);
        let middle = warhorn_mission::battle::rules::USUAL_SPEED;
        assert_eq!(settings.get(Id::CombatSpeed), middle);
        assert_eq!(settings.window_size(), None);
    }
}
