//! Every data file of a module, parsed, plus translations.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use warhorn_formats::ini::ModuleIni;
use warhorn_formats::text::{self as t, decode};
use warhorn_vfs::{GameDir, extension};

use crate::resources::module_ini;
use crate::{Error, Result};

#[derive(Default)]
pub struct Module {
    pub name: String,
    pub ini: ModuleIni,
    pub scripts: Vec<t::Script>,
    pub simple_triggers: Vec<t::Trigger>,
    pub triggers: Vec<t::FullTrigger>,
    pub menus: Vec<t::Menu>,
    pub dialogs: Vec<t::Dialog>,
    pub missions: Vec<t::Mission>,
    pub presentations: Vec<t::Presentation>,
    pub items: Vec<t::Item>,
    pub scene_props: Vec<t::SceneProp>,
    pub map_icons: Vec<t::MapIcon>,
    pub tableaux: Vec<t::Tableau>,
    pub troops: Vec<t::Troop>,
    pub parties: Vec<t::Party>,
    pub party_templates: Vec<t::PartyTemplate>,
    pub factions: Vec<t::Faction>,
    pub quests: Vec<t::Quest>,
    pub strings: Vec<t::Named>,
    pub quick_strings: Vec<t::Named>,
    pub skills: Vec<t::Skill>,
    pub skins: Vec<t::Skin>,
    pub sounds: Option<t::Sounds>,
    pub music: Vec<t::Track>,
    pub actions: Vec<t::Action>,
    pub scenes: Vec<t::SceneDef>,
    pub mesh_resources: Vec<t::MeshResource>,
    pub particle_systems: Vec<t::ParticleSystem>,
    pub postfx: Vec<t::PostFx>,
    pub info_pages: Vec<t::InfoPage>,
    pub dialog_states: Vec<String>,
    pub variables: Vec<String>,
    pub variable_uses: Vec<i64>,
    pub tag_uses: Vec<i64>,
    /// Where the parts of the windows are. What a module leaves out is taken
    /// from Native, whose values come first.
    pub game_variables: Vec<(String, f64)>,
    /// The words of the windows, by their keys.
    pub interface: HashMap<String, String>,
    pub map: Option<t::MapMesh>,
    pub flora_kinds: Vec<t::FloraKind>,
    pub ground_specs: Vec<t::GroundSpec>,
    pub item_modifiers: Vec<t::ItemModifier>,
    pub skyboxes: Vec<t::Skybox>,
    /// Skeleton names from `skeleton_bodies.xml`.
    pub skeleton_bodies: Vec<String>,
    pub font_characters: usize,
    /// Every file that was read, with its record count.
    pub files: Vec<(String, usize)>,
}

/// Loads a module. A file that cannot be parsed is an error.
pub fn load(game: &GameDir, module: &str) -> Result<Module> {
    let (name, ini) = module_ini(game, module)?;
    let mut out = Module {
        name: name.clone(),
        ini,
        ..Module::default()
    };

    let dir = PathBuf::from("Modules").join(&name);
    macro_rules! read {
        ($base:expr, $file:literal, $field:ident, $parse:path, $count:expr) => {{
            let path = $base.join($file);
            let data = game.read(&path)?;
            let value = $parse(&String::from_utf8_lossy(&data)).map_err(|e| Error::Parse {
                file: path.display().to_string(),
                message: e.message,
            })?;
            #[allow(clippy::redundant_closure_call)]
            out.files
                .push(($file.to_owned(), ($count)(&value) as usize));
            out.$field = value.into();
        }};
    }
    macro_rules! list {
        ($base:expr, $file:literal, $field:ident, $parse:path) => {
            read!($base, $file, $field, $parse, |v: &Vec<_>| v.len())
        };
    }

    list!(dir, "scripts.txt", scripts, t::scripts);
    list!(
        dir,
        "simple_triggers.txt",
        simple_triggers,
        t::simple_triggers
    );
    list!(dir, "triggers.txt", triggers, t::full_triggers);
    list!(dir, "menus.txt", menus, t::menus);
    list!(dir, "conversation.txt", dialogs, t::dialogs);
    list!(dir, "mission_templates.txt", missions, t::missions);
    list!(dir, "presentations.txt", presentations, t::presentations);
    list!(dir, "item_kinds1.txt", items, t::items);
    list!(dir, "scene_props.txt", scene_props, t::scene_props);
    list!(dir, "map_icons.txt", map_icons, t::map_icons);
    list!(dir, "tableau_materials.txt", tableaux, t::tableaux);
    list!(dir, "troops.txt", troops, t::troops);
    list!(dir, "parties.txt", parties, t::parties);
    list!(
        dir,
        "party_templates.txt",
        party_templates,
        t::party_templates
    );
    list!(dir, "factions.txt", factions, t::factions);
    list!(dir, "quests.txt", quests, t::quests);
    list!(dir, "strings.txt", strings, t::strings);
    list!(dir, "quick_strings.txt", quick_strings, t::quick_strings);
    list!(dir, "skills.txt", skills, t::skills);
    list!(dir, "skins.txt", skins, t::skins);
    read!(dir, "sounds.txt", sounds, t::sounds, |v: &t::Sounds| v
        .sounds
        .len());
    list!(dir, "music.txt", music, t::music);
    list!(dir, "actions.txt", actions, t::actions);
    list!(dir, "scenes.txt", scenes, t::scenes);
    list!(dir, "meshes.txt", mesh_resources, t::mesh_resources);
    list!(
        dir,
        "particle_systems.txt",
        particle_systems,
        t::particle_systems
    );
    list!(dir, "postfx.txt", postfx, t::postfx);
    list!(dir, "info_pages.txt", info_pages, t::info_pages);
    list!(dir, "dialog_states.txt", dialog_states, t::names);
    list!(dir, "variables.txt", variables, t::names);
    list!(dir, "variable_uses.txt", variable_uses, t::numbers);
    list!(dir, "tag_uses.txt", tag_uses, t::numbers);
    list!(dir, "game_variables.txt", game_variables, t::game_variables);
    read!(dir, "map.txt", map, t::map_mesh, |v: &t::MapMesh| v
        .faces
        .len());

    let native = Path::new("Modules/Native/game_variables.txt");
    if !name.eq_ignore_ascii_case("Native")
        && let Ok(data) = game.read(native)
        && let Ok(mut usual) = t::game_variables(&String::from_utf8_lossy(&data))
    {
        usual.append(&mut out.game_variables);
        out.game_variables = usual;
    }
    if let Ok(data) = game.read(Path::new("languages/en/ui.csv")) {
        out.interface = (t::csv(&String::from_utf8_lossy(&data)).into_iter()).collect();
    }

    // These are the game's, unless the module has its own file of the name:
    // Diplomacy has its own plants, grounds, skies and letters, and draws
    // with names that only its own files have.
    let own = dir.join("Data");
    let data = |file: &str| {
        let own = own.join(file);
        match game.read(&own) {
            Ok(_) => own,
            Err(_) => Path::new("Data").join(file),
        }
    };
    let base = |file: &str| {
        let mut path = data(file);
        path.pop();
        path
    };
    list!(
        base("flora_kinds.txt"),
        "flora_kinds.txt",
        flora_kinds,
        t::flora_kinds
    );
    list!(
        base("ground_specs.txt"),
        "ground_specs.txt",
        ground_specs,
        t::ground_specs
    );
    list!(
        base("item_modifiers.txt"),
        "item_modifiers.txt",
        item_modifiers,
        t::item_modifiers
    );
    list!(base("skyboxes.txt"), "skyboxes.txt", skyboxes, t::skyboxes);

    let skeletons = xml_names(game, &data("skeleton_bodies.xml"), "Skeleton", "name")?;
    out.files
        .push(("skeleton_bodies.xml".into(), skeletons.len()));
    out.skeleton_bodies = skeletons;
    let characters = xml_names(game, &data("font_data.xml"), "character", "code")?.len();
    out.files.push(("font_data.xml".into(), characters));
    out.font_characters = characters;
    Ok(out)
}

impl Module {
    /// Every block of script operations, with a name that says where it is.
    pub fn blocks(&self) -> Vec<(String, &t::Block)> {
        let mut out = Vec::new();
        for script in &self.scripts {
            out.push((format!("script {}", script.name), &script.operations));
        }
        simple(&mut out, "simple_triggers", &self.simple_triggers);
        full(&mut out, "triggers", &self.triggers);
        for menu in &self.menus {
            out.push((menu.id.clone(), &menu.on_enter));
            for option in &menu.options {
                out.push((format!("{} condition", option.id), &option.conditions));
                out.push((format!("{} choice", option.id), &option.consequences));
            }
        }
        for dialog in &self.dialogs {
            out.push((format!("{} condition", dialog.id), &dialog.conditions));
            out.push((format!("{} consequence", dialog.id), &dialog.consequences));
        }
        for mission in &self.missions {
            full(&mut out, &mission.id, &mission.triggers);
        }
        for presentation in &self.presentations {
            simple(&mut out, &presentation.id, &presentation.triggers);
        }
        for item in &self.items {
            simple(&mut out, &item.id, &item.triggers);
        }
        for prop in &self.scene_props {
            simple(&mut out, &prop.id, &prop.triggers);
        }
        for icon in &self.map_icons {
            simple(&mut out, &icon.id, &icon.triggers);
        }
        for tableau in &self.tableaux {
            out.push((tableau.id.clone(), &tableau.operations));
        }
        out
    }
}

fn simple<'a>(out: &mut Vec<(String, &'a t::Block)>, owner: &str, triggers: &'a [t::Trigger]) {
    for (index, trigger) in triggers.iter().enumerate() {
        out.push((format!("{owner} trigger {index}"), &trigger.operations));
    }
}

fn full<'a>(out: &mut Vec<(String, &'a t::Block)>, owner: &str, triggers: &'a [t::FullTrigger]) {
    for (index, trigger) in triggers.iter().enumerate() {
        out.push((
            format!("{owner} trigger {index} condition"),
            &trigger.conditions,
        ));
        out.push((format!("{owner} trigger {index}"), &trigger.consequences));
    }
}
/// The full name of a module and its scenes, without loading the rest.
pub fn module_scenes(game: &GameDir, module: &str) -> Result<(String, Vec<t::SceneDef>)> {
    let (name, _) = module_ini(game, module)?;
    let path = PathBuf::from("Modules").join(&name).join("scenes.txt");
    let data = game.read(&path)?;
    let scenes = t::scenes(&String::from_utf8_lossy(&data)).map_err(|e| Error::Parse {
        file: path.display().to_string(),
        message: e.message,
    })?;
    Ok((name, scenes))
}

/// The noise tables of the terrain generator, from the game's executable.
pub fn noise(game: &GameDir) -> Result<warhorn_terrain::Noise> {
    let file = "mb_warband.exe";
    let data = game.read(&PathBuf::from(file))?;
    warhorn_terrain::Noise::from_executable(&data).ok_or_else(|| Error::Parse {
        file: file.to_owned(),
        message: "the noise tables of the terrain generator were not found".to_owned(),
    })
}

/// The values of one attribute of every element with a given tag.
fn xml_names(game: &GameDir, file: &Path, tag: &str, attribute: &str) -> Result<Vec<String>> {
    let data = game.read(file)?;
    let text = String::from_utf8_lossy(&data);
    let document = roxmltree::Document::parse(&text).map_err(|e| Error::Parse {
        file: file.display().to_string(),
        message: e.to_string(),
    })?;
    Ok((document.descendants())
        .filter(|n| n.has_tag_name(tag))
        .filter_map(|n| n.attribute(attribute).map(str::to_owned))
        .collect())
}

impl Module {
    /// Replaces the text of the module with its translation, where there is one.
    pub fn translate(&mut self, translation: &Translation) {
        let set = |key: &str, text: &mut String| {
            if let Some(found) = translation.texts.get(key) {
                text.clone_from(found);
            }
        };
        let plural = |id: &str| format!("{id}_pl");
        for string in self.strings.iter_mut().chain(&mut self.quick_strings) {
            set(&string.id, &mut string.text);
        }
        for menu in &mut self.menus {
            set(&menu.id, &mut menu.text);
            for option in &mut menu.options {
                set(&option.id, &mut option.text);
            }
        }
        for line in &mut self.dialogs {
            set(&line.id, &mut line.text);
        }
        for troop in &mut self.troops {
            set(&troop.id, &mut troop.name);
            set(&plural(&troop.id), &mut troop.plural);
        }
        for item in &mut self.items {
            set(&item.id, &mut item.name);
            set(&plural(&item.id), &mut item.plural);
        }
        for faction in &mut self.factions {
            set(&faction.id, &mut faction.name);
        }
        for party in &mut self.parties {
            set(&party.id, &mut party.name);
        }
        for template in &mut self.party_templates {
            set(&template.id, &mut template.name);
        }
        for quest in &mut self.quests {
            set(&quest.id, &mut quest.name);
        }
        for skill in &mut self.skills {
            set(&skill.id, &mut skill.name);
            set(&format!("{}_desc", skill.id), &mut skill.description);
        }
        let words = translation.texts.iter();
        let words = words.filter(|(key, _)| key.starts_with("ui_"));
        (self.interface).extend(words.map(|(key, text)| (key.clone(), text.clone())));
    }
}

/// The translation of one module into one language.
#[derive(Default)]
pub struct Translation {
    texts: HashMap<String, String>,
    pub files: usize,
}

impl Translation {
    /// Reads `Modules/<module>/languages/<language>/*.csv`, and the words of the
    /// windows, which are the same in all modules.
    pub fn load(game: &GameDir, module: &str, language: &str) -> Result<Self> {
        let prefix = format!("modules/{module}/languages/{language}/").to_lowercase();
        let mut out = Self::default();
        let shared = format!("languages/{language}/ui.csv");
        if let Ok(data) = game.read(Path::new(&shared)) {
            out.texts.extend(t::csv(&String::from_utf8_lossy(&data)));
        }
        for file in game.files()? {
            let path = file.to_string_lossy().replace('\\', "/").to_lowercase();
            if path.starts_with(&prefix) && extension(&file) == "csv" {
                let data = game.read(&file)?;
                out.texts.extend(t::csv(&String::from_utf8_lossy(&data)));
                out.files += 1;
            }
        }
        Ok(out)
    }

    pub fn is_empty(&self) -> bool {
        self.files == 0
    }

    /// The translated text for a key, or else the decoded original.
    pub fn get(&self, key: &str, original: &str) -> String {
        match self.texts.get(key) {
            Some(text) => text.clone(),
            None => decode(original),
        }
    }
}
