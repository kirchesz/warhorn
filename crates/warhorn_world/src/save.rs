//! Saved games. A file holds everything that the hash of the campaign covers,
//! and the hash itself, so that a game that was read back wrongly is noticed.
//! The module and the map are not in it, only the name of the module.

use std::sync::Arc;

use warhorn_data::Module;
use warhorn_script::{Damaged, Machine, Reader, Store, stored};

use crate::battles::Battle;
use crate::parties::{Ai, Party, Stack};
use crate::realm::{Dress, Message, Mission, Notes, Quest, Realm};
use crate::travel::{Course, Encounter, Rest, Travel};
use crate::troops::{Slot, Troop};
use crate::{Stage, World, campaign};

const MAGIC: &[u8] = b"Warhorn save\0";
/// Changes whenever the format does.
const VERSION: u64 = 5;
/// The fourth version did not know which troop the player plays.
const WITHOUT_PLAYER_TROOP: u64 = 4;
/// The third version did not know whom the player has brought down.
const WITHOUT_TALLY: u64 = 3;
/// The second version did not know what books add to skills.
const WITHOUT_BOOKS: u64 = 2;
/// The first version did not know the smoke over villages. It is still read.
const WITHOUT_SMOKE: u64 = 1;

stored!(Slot {
    item,
    modifier,
    amount
});
stored!(Troop {
    name,
    plural,
    flags,
    faction,
    upgrades,
    equipment,
    bag,
    attributes,
    level,
    experience,
    proficiencies,
    skills,
    gold,
    age,
    health,
    points,
    equips_itself,
});
stored!(Stack {
    troop,
    count,
    wounded,
    experience
});
stored!(Ai {
    behavior,
    object,
    target,
    patrol_radius,
    initiative,
    aggressiveness,
    courage,
    helpfulness,
    bandit_attraction,
});
stored!(Course {
    town,
    opponent,
    joined,
    now,
    peace,
    truce,
    speed,
    sight,
    way
});
stored!(Party {
    name,
    extra_text,
    flags,
    template,
    faction,
    position,
    members,
    prisoners,
    attached_to,
    ai,
    course,
    morale,
    marshall,
    banner,
    gold,
});
stored!(Message {
    text,
    color,
    logged
});
stored!(Quest {
    active,
    succeeded,
    failed,
    concluded,
    finished,
    giver,
    title,
    text
});
stored!(Notes {
    shown,
    lines,
    pictures
});
stored!(Dress { flags, items });
stored!(Mission {
    scene,
    template,
    entry,
    site,
    visitors,
    requested,
    is_battle,
    enemy,
    advantage,
    dress,
});
stored!(Realm {
    hours,
    relations,
    faction_names,
    faction_colors,
    quests,
    notes,
    messages,
    hides_messages,
    mission,
    menu,
    probabilities,
    merchandise_quality,
    achievements,
    statistics,
    price_rates,
    destroyed,
    limits,
    spawn_radius,
    party_limits,
});
stored!(Rest {
    until,
    speed,
    attackable,
    interactive
});
stored!(Encounter {
    party,
    second,
    is_attacker
});
stored!(Battle {
    defender,
    attacker,
    start,
    next
});
stored!(Travel {
    steps,
    rest,
    encounter,
    meeting,
    battles,
    seen
});

/// What a list of saved games shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub module: String,
    /// Whose game it is and when, for people.
    pub title: String,
}

stored!(Header { module, title });

fn header(reader: &mut Reader) -> Result<(u64, Header), String> {
    let rest = (reader.0.strip_prefix(MAGIC)).ok_or("this is not a saved game of Warhorn")?;
    reader.0 = rest;
    let broken = |e: Damaged| e.to_string();
    let version = u64::restore(reader).map_err(broken)?;
    if !(WITHOUT_SMOKE..=VERSION).contains(&version) {
        return Err(format!(
            "the game was saved in format {version}, and this version reads up to {VERSION}"
        ));
    }
    Ok((version, Header::restore(reader).map_err(broken)?))
}

/// Reads only what a file says about itself.
pub fn read_header(bytes: &[u8]) -> Result<Header, String> {
    header(&mut Reader(bytes)).map(|(_, header)| header)
}

/// Writes the whole campaign. The player must be on the map: a scene that is
/// open is not saved.
pub fn save(machine: &Machine<World>, title: &str) -> Vec<u8> {
    let World {
        module,
        map: _,
        rules: _,
        troops,
        parties,
        realm,
        travel,
        stage,
        smoke,
        book_skills,
        tally,
        player_troop,
        ui: _,
        cues: _,
        easel: _,
        options: _,
    } = &machine.host;
    let mut out = MAGIC.to_vec();
    VERSION.store(&mut out);
    let header = Header {
        module: module.name.clone(),
        title: title.to_owned(),
    };
    header.store(&mut out);
    machine.hash().store(&mut out);
    machine.state.store(&mut out);
    machine.store_clock(&mut out);
    troops.store(&mut out);
    parties.store(&mut out);
    realm.store(&mut out);
    travel.store(&mut out);
    stage.passages.store(&mut out);
    smoke.store(&mut out);
    book_skills.store(&mut out);
    tally.store(&mut out);
    player_troop.store(&mut out);
    out
}

/// Reads a campaign of this module.
pub fn load(module: &Arc<Module>, bytes: &[u8]) -> Result<Machine<World>, String> {
    let mut reader = Reader(bytes);
    let (version, header) = header(&mut reader)?;
    if header.module != module.name {
        return Err(format!(
            "the game belongs to the module {:?}, not to {:?}",
            header.module, module.name
        ));
    }
    let mut machine = campaign(Arc::clone(module), 0);
    let hash = fill(&mut machine, &mut reader, version).map_err(|e| e.to_string())?;
    if machine.hash() != hash {
        return Err("the saved game does not match its own hash".to_owned());
    }
    Ok(machine)
}

fn fill(machine: &mut Machine<World>, from: &mut Reader, version: u64) -> Result<u64, Damaged> {
    let hash = u64::restore(from)?;
    machine.state = Store::restore(from)?;
    machine.restore_clock(from)?;
    let world = &mut machine.host;
    let counts = (world.troops.len(), world.realm.quests.len());
    world.troops = Store::restore(from)?;
    world.parties = Store::restore(from)?;
    world.realm = Store::restore(from)?;
    world.travel = Store::restore(from)?;
    world.stage = Stage {
        passages: Store::restore(from)?,
        ..Stage::default()
    };
    if version > WITHOUT_SMOKE {
        world.smoke = Store::restore(from)?;
    }
    if version > WITHOUT_BOOKS {
        world.book_skills = Store::restore(from)?;
    }
    if version > WITHOUT_TALLY {
        world.tally = Store::restore(from)?;
    }
    world.player_troop = if version > WITHOUT_PLAYER_TROOP {
        Store::restore(from)?
    } else {
        crate::PLAYER
    };
    if counts != (world.troops.len(), world.realm.quests.len()) {
        return Err(Damaged("the module has other troops or quests"));
    }
    if !from.0.is_empty() {
        return Err(Damaged("something is left at the end"));
    }
    Ok(hash)
}
