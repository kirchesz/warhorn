//! One parser per module file. Each reads its file to the last token.
//!
//! Fields whose meaning is not confirmed are kept as raw numbers.

use super::script::{block, triggers};
use super::{Block, Tokens, Trigger};
use crate::{ParseError, Result};

/// Runs a parser and requires that it consumed everything.
fn whole<T>(text: &str, parse: impl FnOnce(&mut Tokens) -> Result<T>) -> Result<T> {
    let mut t = Tokens::new(text);
    let value = parse(&mut t)?;
    t.finish()?;
    Ok(value)
}

/// `header`, a count, then that many records.
fn records<T>(
    text: &str,
    header: &str,
    item: impl FnMut(&mut Tokens) -> Result<T>,
) -> Result<Vec<T>> {
    whole(text, |t| {
        t.header(header)?;
        t.counted(item)
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    pub name: String,
    pub operations: Block,
}

pub fn scripts(text: &str) -> Result<Vec<Script>> {
    records(text, "scriptsfile", |t| {
        let name = t.string()?;
        t.int()?;
        Ok(Script {
            name,
            operations: block(t)?,
        })
    })
}

pub fn simple_triggers(text: &str) -> Result<Vec<Trigger>> {
    whole(text, |t| {
        t.header("simple_triggers_file")?;
        triggers(t)
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct FullTrigger {
    pub check_interval: f32,
    pub delay_interval: f32,
    pub rearm_interval: f32,
    pub conditions: Block,
    pub consequences: Block,
}

fn full_trigger(t: &mut Tokens) -> Result<FullTrigger> {
    let [check_interval, delay_interval, rearm_interval] = t.floats()?;
    Ok(FullTrigger {
        check_interval,
        delay_interval,
        rearm_interval,
        conditions: block(t)?,
        consequences: block(t)?,
    })
}

pub fn full_triggers(text: &str) -> Result<Vec<FullTrigger>> {
    records(text, "triggersfile", full_trigger)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub id: String,
    pub flags: i64,
    pub text: String,
    pub mesh: String,
    pub on_enter: Block,
    pub options: Vec<MenuOption>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuOption {
    pub id: String,
    pub conditions: Block,
    pub text: String,
    pub consequences: Block,
    pub door_name: String,
}

pub fn menus(text: &str) -> Result<Vec<Menu>> {
    records(text, "menusfile", |t| {
        Ok(Menu {
            id: t.string()?,
            flags: t.int()?,
            text: t.string()?,
            mesh: t.string()?,
            on_enter: block(t)?,
            options: t.counted(|t| {
                Ok(MenuOption {
                    id: t.string()?,
                    conditions: block(t)?,
                    text: t.string()?,
                    consequences: block(t)?,
                    door_name: t.string()?,
                })
            })?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    pub id: String,
    pub partner: i64,
    pub input_state: i64,
    pub conditions: Block,
    pub text: String,
    pub output_state: i64,
    pub consequences: Block,
    pub voice: String,
}

pub fn dialogs(text: &str) -> Result<Vec<Dialog>> {
    records(text, "dialogsfile", |t| {
        Ok(Dialog {
            id: t.string()?,
            partner: t.int()?,
            input_state: t.int()?,
            conditions: block(t)?,
            text: t.string()?,
            output_state: t.int()?,
            consequences: block(t)?,
            voice: t.string()?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mission {
    pub id: String,
    pub name: String,
    pub flags: i64,
    pub kind: i64,
    pub description: String,
    pub spawns: Vec<Spawn>,
    pub triggers: Vec<FullTrigger>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spawn {
    /// Entry point, flags, override flags, AI flags and troop count.
    pub values: [i64; 5],
    pub equipment: Vec<i64>,
}

pub fn missions(text: &str) -> Result<Vec<Mission>> {
    records(text, "missionsfile", |t| {
        Ok(Mission {
            id: t.string()?,
            name: t.string()?,
            flags: t.int()?,
            kind: t.int()?,
            description: t.string()?,
            spawns: t.counted(|t| {
                Ok(Spawn {
                    values: t.ints()?,
                    equipment: t.counted(Tokens::int)?,
                })
            })?,
            triggers: t.counted(full_trigger)?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Presentation {
    pub id: String,
    pub flags: i64,
    pub mesh: String,
    pub triggers: Vec<Trigger>,
}

pub fn presentations(text: &str) -> Result<Vec<Presentation>> {
    records(text, "presentationsfile", |t| {
        Ok(Presentation {
            id: t.string()?,
            flags: t.int()?,
            mesh: t.string()?,
            triggers: triggers(t)?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub plural: String,
    /// Mesh names and the modifier bits that select them.
    pub meshes: Vec<(String, i64)>,
    pub flags: i64,
    pub capabilities: i64,
    pub value: i64,
    pub modifiers: i64,
    pub weight: f32,
    pub abundance: i64,
    /// Head, body and leg armor, difficulty, hit points, speed, missile
    /// speed, size, ammunition, thrust and swing damage.
    pub stats: [i64; 11],
    pub factions: Vec<i64>,
    pub triggers: Vec<Trigger>,
}

pub fn items(text: &str) -> Result<Vec<Item>> {
    records(text, "itemsfile", |t| {
        let (id, name, plural) = (t.string()?, t.string()?, t.string()?);
        let meshes = t.counted(|t| Ok((t.string()?, t.int()?)))?;
        let [flags, capabilities, value, modifiers] = t.ints()?;
        let weight = t.float()?;
        let abundance = t.int()?;
        Ok(Item {
            id,
            name,
            plural,
            meshes,
            flags,
            capabilities,
            value,
            modifiers,
            weight,
            abundance,
            stats: t.ints()?,
            factions: t.counted(Tokens::int)?,
            triggers: triggers(t)?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneProp {
    pub id: String,
    pub flags: i64,
    pub hit_points: i64,
    pub mesh: String,
    /// `0` means there is no collision body.
    pub body: String,
    pub triggers: Vec<Trigger>,
}

pub fn scene_props(text: &str) -> Result<Vec<SceneProp>> {
    records(text, "scene_propsfile", |t| {
        Ok(SceneProp {
            id: t.string()?,
            flags: t.int()?,
            hit_points: t.int()?,
            mesh: t.string()?,
            body: t.string()?,
            triggers: triggers(t)?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapIcon {
    pub id: String,
    pub flags: i64,
    pub mesh: String,
    pub scale: f32,
    pub sound: i64,
    pub offset: [f32; 3],
    pub triggers: Vec<Trigger>,
}

pub fn map_icons(text: &str) -> Result<Vec<MapIcon>> {
    records(text, "map_icons_file", |t| {
        Ok(MapIcon {
            id: t.string()?,
            flags: t.int()?,
            mesh: t.string()?,
            scale: t.float()?,
            sound: t.int()?,
            offset: t.floats()?,
            triggers: triggers(t)?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tableau {
    pub id: String,
    pub flags: i64,
    pub material: String,
    /// Size of the render target and the area of the mesh it shows.
    pub values: [i64; 6],
    pub operations: Block,
}

/// This file has no header line, only a count.
pub fn tableaux(text: &str) -> Result<Vec<Tableau>> {
    whole(text, |t| {
        t.counted(|t| {
            Ok(Tableau {
                id: t.string()?,
                flags: t.int()?,
                material: t.string()?,
                values: t.ints()?,
                operations: block(t)?,
            })
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Troop {
    pub id: String,
    pub name: String,
    pub plural: String,
    pub image: String,
    pub flags: i64,
    pub scene: i64,
    pub reserved: i64,
    pub faction: i64,
    pub upgrades: [i64; 2],
    /// Item index and modifier; -1 is an empty slot.
    pub inventory: Vec<[i64; 2]>,
    /// Strength, agility, intelligence, charisma, level.
    pub attributes: [i64; 5],
    pub proficiencies: [i64; 7],
    pub skills: [i64; 6],
    pub face_keys: [i64; 8],
}

const INVENTORY_SLOTS: usize = 64;

pub fn troops(text: &str) -> Result<Vec<Troop>> {
    records(text, "troopsfile", |t| {
        let (id, name, plural) = (t.string()?, t.string()?, t.string()?);
        let image = t.string()?;
        let [flags, scene, reserved, faction, first, second] = t.ints()?;
        Ok(Troop {
            id,
            name,
            plural,
            image,
            flags,
            scene,
            reserved,
            faction,
            upgrades: [first, second],
            inventory: t.list(INVENTORY_SLOTS, Tokens::ints)?,
            attributes: t.ints()?,
            proficiencies: t.ints()?,
            skills: t.ints()?,
            face_keys: t.ints()?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    pub troop: i64,
    pub count: i64,
    pub wounded: i64,
    pub flags: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Party {
    pub id: String,
    pub name: String,
    /// Flags, menu, template, faction, two personalities, AI behavior and two
    /// AI targets.
    pub values: [i64; 9],
    /// Three map positions.
    pub positions: [f32; 6],
    pub stacks: Vec<Stack>,
    pub bearing: f32,
}

pub fn parties(text: &str) -> Result<Vec<Party>> {
    whole(text, |t| {
        t.header("partiesfile")?;
        let count = t.count()?;
        t.int()?;
        t.list(count, |t| {
            let [_, _, _] = t.ints()?;
            let (id, name) = (t.string()?, t.string()?);
            let values = t.ints()?;
            let positions = t.floats()?;
            t.float()?;
            let stacks = t.counted(|t| {
                let [troop, count, wounded, flags] = t.ints()?;
                Ok(Stack {
                    troop,
                    count,
                    wounded,
                    flags,
                })
            })?;
            Ok(Party {
                id,
                name,
                values,
                positions,
                stacks,
                bearing: t.float()?,
            })
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartyTemplate {
    pub id: String,
    pub name: String,
    pub flags: i64,
    pub menu: i64,
    pub faction: i64,
    pub personality: i64,
    /// Troop, minimum, maximum and flags of the stacks that are used.
    pub stacks: Vec<[i64; 4]>,
}

const TEMPLATE_STACKS: usize = 6;

pub fn party_templates(text: &str) -> Result<Vec<PartyTemplate>> {
    records(text, "partytemplatesfile", |t| {
        let (id, name) = (t.string()?, t.string()?);
        let [flags, menu, faction, personality] = t.ints()?;
        let mut stacks = Vec::new();
        for _ in 0..TEMPLATE_STACKS {
            let troop = t.int()?;
            if troop >= 0 {
                let [min, max, flags] = t.ints()?;
                stacks.push([troop, min, max, flags]);
            }
        }
        Ok(PartyTemplate {
            id,
            name,
            flags,
            menu,
            faction,
            personality,
            stacks,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Faction {
    pub id: String,
    pub name: String,
    pub flags: i64,
    pub color: i64,
    pub relations: Vec<f32>,
    pub ranks: Vec<String>,
}

pub fn factions(text: &str) -> Result<Vec<Faction>> {
    whole(text, |t| {
        t.header("factionsfile")?;
        let count = t.count()?;
        t.list(count, |t| {
            Ok(Faction {
                id: t.string()?,
                name: t.string()?,
                flags: t.int()?,
                color: t.int()?,
                relations: t.list(count, Tokens::float)?,
                ranks: t.counted(Tokens::string)?,
            })
        })
    })
}

/// A record that is only an id and some text fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub id: String,
    pub text: String,
}

fn named(t: &mut Tokens) -> Result<Named> {
    Ok(Named {
        id: t.string()?,
        text: t.string()?,
    })
}

pub fn strings(text: &str) -> Result<Vec<Named>> {
    records(text, "stringsfile", named)
}

pub fn quick_strings(text: &str) -> Result<Vec<Named>> {
    whole(text, |t| t.counted(named))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quest {
    pub id: String,
    pub name: String,
    pub flags: i64,
    pub description: String,
}

pub fn quests(text: &str) -> Result<Vec<Quest>> {
    records(text, "questsfile", |t| {
        Ok(Quest {
            id: t.string()?,
            name: t.string()?,
            flags: t.int()?,
            description: t.string()?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct InfoPage {
    pub id: String,
    pub name: String,
    pub text: String,
}

pub fn info_pages(text: &str) -> Result<Vec<InfoPage>> {
    records(text, "infopagesfile", |t| {
        Ok(InfoPage {
            id: t.string()?,
            name: t.string()?,
            text: t.string()?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub flags: i64,
    pub max_level: i64,
    pub description: String,
}

pub fn skills(text: &str) -> Result<Vec<Skill>> {
    whole(text, |t| {
        t.counted(|t| {
            Ok(Skill {
                id: t.string()?,
                name: t.string()?,
                flags: t.int()?,
                max_level: t.int()?,
                description: t.string()?,
            })
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sounds {
    /// File names and flags.
    pub samples: Vec<(String, i64)>,
    pub sounds: Vec<Sound>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub id: String,
    pub flags: i64,
    /// Sample index and a second number.
    pub samples: Vec<(i64, i64)>,
}

pub fn sounds(text: &str) -> Result<Sounds> {
    whole(text, |t| {
        t.header("soundsfile")?;
        Ok(Sounds {
            samples: t.counted(|t| Ok((t.string()?, t.int()?)))?,
            sounds: t.counted(|t| {
                Ok(Sound {
                    id: t.string()?,
                    flags: t.int()?,
                    samples: t.counted(|t| Ok((t.int()?, t.int()?)))?,
                })
            })?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub file: String,
    pub flags: i64,
    pub continue_flags: i64,
}

pub fn music(text: &str) -> Result<Vec<Track>> {
    whole(text, |t| {
        t.counted(|t| {
            Ok(Track {
                file: t.string()?,
                flags: t.int()?,
                continue_flags: t.int()?,
            })
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: String,
    pub flags: i64,
    pub master_flags: i64,
    pub sequences: Vec<Sequence>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    pub duration: f32,
    pub animation: String,
    pub begin: i64,
    pub end: i64,
    pub flags: i64,
    pub flags2: i64,
    pub displacement: [f32; 3],
    pub ragdoll: f32,
}

pub fn actions(text: &str) -> Result<Vec<Action>> {
    whole(text, |t| {
        t.counted(|t| {
            Ok(Action {
                name: t.string()?,
                flags: t.int()?,
                master_flags: t.int()?,
                sequences: t.counted(|t| {
                    Ok(Sequence {
                        duration: t.float()?,
                        animation: t.string()?,
                        begin: t.int()?,
                        end: t.int()?,
                        flags: t.int()?,
                        flags2: t.int()?,
                        displacement: t.floats()?,
                        ragdoll: t.float()?,
                    })
                })?,
            })
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeshResource {
    pub id: String,
    pub flags: i64,
    pub mesh: String,
    /// Position, rotation and scale.
    pub transform: [f32; 9],
}

pub fn mesh_resources(text: &str) -> Result<Vec<MeshResource>> {
    whole(text, |t| {
        t.counted(|t| {
            Ok(MeshResource {
                id: t.string()?,
                flags: t.int()?,
                mesh: t.string()?,
                transform: t.floats()?,
            })
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParticleSystem {
    pub id: String,
    pub flags: i64,
    pub mesh: String,
    /// Rate, life, damping, gravity, turbulence, five pairs of keys, the
    /// emission box and velocity, rotation speed and damping.
    pub values: [f32; 35],
}

pub fn particle_systems(text: &str) -> Result<Vec<ParticleSystem>> {
    records(text, "particle_systemsfile", |t| {
        Ok(ParticleSystem {
            id: t.string()?,
            flags: t.int()?,
            mesh: t.string()?,
            values: t.floats()?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct PostFx {
    pub id: String,
    pub flags: i64,
    pub tonemap: i64,
    pub values: [f32; 12],
}

pub fn postfx(text: &str) -> Result<Vec<PostFx>> {
    records(text, "postfx_paramsfile", |t| {
        Ok(PostFx {
            id: t.string()?,
            flags: t.int()?,
            tonemap: t.int()?,
            values: t.floats()?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneDef {
    pub id: String,
    pub name: String,
    pub flags: i64,
    pub mesh: String,
    pub body: String,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub water_level: f32,
    /// A hex terrain code, or `0` for none.
    pub terrain_code: String,
    pub passages: Vec<String>,
    pub chests: Vec<String>,
    pub outer_terrain: String,
}

pub fn scenes(text: &str) -> Result<Vec<SceneDef>> {
    records(text, "scenesfile", |t| {
        let (id, name) = (t.string()?, t.string()?);
        let flags = t.int()?;
        let (mesh, body) = (t.string()?, t.string()?);
        Ok(SceneDef {
            id,
            name,
            flags,
            mesh,
            body,
            min: t.floats()?,
            max: t.floats()?,
            water_level: t.float()?,
            terrain_code: t.string()?,
            passages: t.counted(Tokens::string)?,
            chests: t.counted(Tokens::string)?,
            outer_terrain: t.string()?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    pub name: String,
    pub flags: i64,
    pub body: String,
    pub calf: String,
    pub hand: String,
    pub head: String,
    pub face_keys: Vec<FaceKey>,
    pub hair_meshes: Vec<String>,
    pub beard_meshes: Vec<String>,
    pub hair_materials: Vec<String>,
    pub beard_materials: Vec<String>,
    pub faces: Vec<FaceTexture>,
    /// Voice type and sound id.
    pub voices: Vec<(i64, String)>,
    pub skeleton: String,
    pub scale: f32,
    pub particle_systems: [i64; 2],
    pub constraints: Vec<FaceConstraint>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceKey {
    pub id: String,
    pub values: [i64; 2],
    pub range: [f32; 2],
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceTexture {
    pub material: String,
    pub color: i64,
    pub hair_materials: Vec<String>,
    pub hair_colors: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceConstraint {
    pub limit: f32,
    pub comparison: i64,
    /// Weight and face key index.
    pub terms: Vec<(f32, i64)>,
}

fn face_texture(t: &mut Tokens) -> Result<FaceTexture> {
    let material = t.string()?;
    let color = t.int()?;
    let materials = t.count()?;
    let colors = t.count()?;
    Ok(FaceTexture {
        material,
        color,
        hair_materials: t.list(materials, Tokens::string)?,
        hair_colors: t.list(colors, Tokens::int)?,
    })
}

pub fn skins(text: &str) -> Result<Vec<Skin>> {
    records(text, "skins_file", |t| {
        Ok(Skin {
            name: t.string()?,
            flags: t.int()?,
            body: t.string()?,
            calf: t.string()?,
            hand: t.string()?,
            head: t.string()?,
            face_keys: t.counted(|t| {
                Ok(FaceKey {
                    id: t.string()?,
                    values: t.ints()?,
                    range: t.floats()?,
                    name: t.string()?,
                })
            })?,
            hair_meshes: t.counted(Tokens::string)?,
            beard_meshes: t.counted(Tokens::string)?,
            hair_materials: t.counted(Tokens::string)?,
            beard_materials: t.counted(Tokens::string)?,
            faces: t.counted(face_texture)?,
            voices: t.counted(|t| Ok((t.int()?, t.string()?)))?,
            skeleton: t.string()?,
            scale: t.float()?,
            particle_systems: t.ints()?,
            constraints: t.counted(|t| {
                Ok(FaceConstraint {
                    limit: t.float()?,
                    comparison: t.int()?,
                    terms: t.counted(|t| Ok((t.float()?, t.int()?)))?,
                })
            })?,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapMesh {
    pub vertices: Vec<[f32; 3]>,
    pub faces: Vec<MapFace>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapFace {
    pub terrain: i64,
    pub unknown: i64,
    pub vertices: Vec<usize>,
}

pub fn map_mesh(text: &str) -> Result<MapMesh> {
    whole(text, |t| {
        let vertices = t.counted(Tokens::floats)?;
        let faces = t.counted(|t| {
            let [terrain, unknown] = t.ints()?;
            let count = t.count()?;
            Ok(MapFace {
                terrain,
                unknown,
                vertices: t.list(count, |t| match usize::try_from(t.int()?) {
                    Ok(index) if index < vertices.len() => Ok(index),
                    _ => t.error("map vertex index out of range"),
                })?,
            })
        })?;
        Ok(MapMesh { vertices, faces })
    })
}

/// `dialog_states.txt`, `variables.txt`: one name per token.
pub fn names(text: &str) -> Result<Vec<String>> {
    let mut t = Tokens::new(text);
    let mut out = Vec::new();
    while !t.is_done() {
        out.push(t.string()?);
    }
    Ok(out)
}

/// `variable_uses.txt`, `tag_uses.txt`: one number per token.
pub fn numbers(text: &str) -> Result<Vec<i64>> {
    let mut t = Tokens::new(text);
    let mut out = Vec::new();
    while !t.is_done() {
        out.push(t.int()?);
    }
    Ok(out)
}

/// `game_variables.txt`: `name = number` lines with `#` comments.
pub fn game_variables(text: &str) -> Result<Vec<(String, f64)>> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let value = line
            .split_once('=')
            .and_then(|(k, v)| Some((k.trim(), number(v.trim())?)));
        match value {
            Some((key, value)) => out.push((key.to_owned(), value)),
            None => {
                return Err(ParseError {
                    offset: 0,
                    message: format!("line {}: expected `name = number`", index + 1),
                });
            }
        }
    }
    Ok(out)
}

/// A decimal or `0x` number.
fn number(text: &str) -> Option<f64> {
    let text = text.trim_end_matches(';');
    match text.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok().map(f64::from),
        None => text.parse().ok(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloraKind {
    pub id: String,
    pub flags: i64,
    pub variants: Vec<FloraVariant>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloraVariant {
    pub mesh: String,
    pub body: String,
    /// The second mesh and body that trees have.
    pub alternative: Option<(String, String)>,
}

/// Flora flags that mark trees, which list two meshes per variant.
const FLORA_TREE: i64 = 0x0040_0000 | 0x0200_0000;

pub fn flora_kinds(text: &str) -> Result<Vec<FloraKind>> {
    whole(text, |t| {
        t.counted(|t| {
            let id = t.string()?;
            let flags = t.int()?;
            Ok(FloraKind {
                id,
                flags,
                variants: t.counted(|t| {
                    let (mesh, body) = (t.string()?, t.string()?);
                    let alternative = if flags & FLORA_TREE != 0 {
                        Some((t.string()?, t.string()?))
                    } else {
                        None
                    };
                    Ok(FloraVariant {
                        mesh,
                        body,
                        alternative,
                    })
                })?,
            })
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroundSpec {
    pub id: String,
    pub flags: i64,
    pub material: String,
    pub uv_scale: f32,
    pub multitex_material: String,
    pub color: [f32; 3],
}

pub fn ground_specs(text: &str) -> Result<Vec<GroundSpec>> {
    let mut t = Tokens::new(text);
    let mut out = Vec::new();
    while !t.is_done() {
        out.push(GroundSpec {
            id: t.string()?,
            flags: t.int()?,
            material: t.string()?,
            uv_scale: t.float()?,
            multitex_material: t.string()?,
            color: t.floats()?,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemModifier {
    pub id: String,
    pub name: String,
    pub price_factor: f32,
    pub rarity: f32,
}

pub fn item_modifiers(text: &str) -> Result<Vec<ItemModifier>> {
    let mut t = Tokens::new(text);
    let mut out = Vec::new();
    while !t.is_done() {
        out.push(ItemModifier {
            id: t.string()?,
            name: t.string()?,
            price_factor: t.float()?,
            rarity: t.float()?,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skybox {
    pub mesh: String,
    pub flags: i64,
    pub sun_heading: f32,
    pub sun_altitude: f32,
    pub flare_strength: f32,
    pub postfx: String,
    pub sun_color: [f32; 3],
    pub hemisphere_color: [f32; 3],
    pub ambient_color: [f32; 3],
    pub fog_start: f32,
    pub fog_color: i64,
}

pub fn skyboxes(text: &str) -> Result<Vec<Skybox>> {
    whole(text, |t| {
        t.counted(|t| {
            let mesh = t.string()?;
            let flags = t.int()?;
            let [sun_heading, sun_altitude, flare_strength] = t.floats()?;
            Ok(Skybox {
                mesh,
                flags,
                sun_heading,
                sun_altitude,
                flare_strength,
                postfx: t.string()?,
                sun_color: t.floats()?,
                hemisphere_color: t.floats()?,
                ambient_color: t.floats()?,
                fog_start: t.float()?,
                fog_color: t.int()?,
            })
        })
    })
}

/// A translation: `key|text` lines.
pub fn csv(text: &str) -> Vec<(String, String)> {
    (text.trim_start_matches('\u{feff}').lines())
        .filter_map(|line| line.split_once('|'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim_end().to_owned()))
        .collect()
}
