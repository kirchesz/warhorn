//! The campaign: troops, parties, factions, quests, time and the map, and the
//! operations that let scripts change them. No window, no Bevy.

pub mod agents;
mod battles;
pub mod camera;
pub mod cues;
pub mod doors;
pub mod keys;
pub mod links;
pub mod listing;
pub mod loadout;
mod map;
pub mod modifiers;
pub mod overlays;
mod parties;
mod paths;
pub mod realm;
pub mod save;
pub mod screens;
pub mod spawns;
mod speed;
pub mod stage;
pub mod tableaux;
pub mod travel;
mod troops;
pub mod windows;

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use warhorn_data::Module;
use warhorn_formats::text::decode;
use warhorn_script::{Call, Each, Entry, Fault, Host, Kind, Machine, Outcome, Program};

pub use battles::Battle;
pub use cues::Cues;
pub use map::Map;
pub use parties::{Ai, Party, Stack};
pub use paths::{Point, distance};
pub use realm::{Dress, Message, Mission, Notes, Quest, Realm};
pub use screens::Ui;
pub use speed::{Rules, Speed, read_books};
pub use stage::Stage;
pub use travel::Travel;
pub use troops::{EQUIPMENT, demand, fits};
pub use troops::{Slot, Troop};

/// The player is the first troop and leads the first party.
pub const PLAYER: i64 = 0;
pub const MAIN_PARTY: i64 = 0;
pub const NOBODY: i64 = -1;

pub struct World {
    pub module: Arc<Module>,
    pub map: Map,
    pub rules: Rules,
    pub troops: Vec<Troop>,
    /// A removed party leaves an empty place, so ids stay the same.
    pub parties: Vec<Option<Party>>,
    pub realm: Realm,
    /// Time and movement on the map.
    pub travel: Travel,
    /// The mission that is running.
    pub stage: Stage,
    /// Particles over parties on the map: the party and the system.
    pub smoke: Vec<(i64, i64)>,
    /// What books of reference add to skills, as the module says: troop, skill
    /// and levels. See [`speed::read_books`].
    pub book_skills: Vec<[i64; 3]>,
    /// Whom the player has brought down in scenes since the campaign began:
    /// enemies killed, enemies wounded, own killed and own wounded. The
    /// statistics of the player show it.
    pub tally: [i64; 4],
    /// The troop that the player plays in scenes: trp_player, unless a
    /// script said otherwise with `set_player_troop`.
    pub player_troop: i64,
    /// The screen that is open. It does not count as the state of the campaign.
    pub ui: Ui,
    /// Neither does what can be heard and seen for a moment.
    pub cues: Cues,
    /// The options that scripts can ask for. They belong to the player and not
    /// to the campaign.
    pub options: Options,
    /// The picture that a script is painting.
    pub easel: tableaux::Easel,
}

/// How much damage the player and the friends take, how well others fight and
/// campaign, how fast fights are, and how many fight at once.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub values: [i64; 6],
    /// Whether a script has changed one.
    pub changed: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            values: [2, 2, 0, 0, 2, 150],
            changed: false,
        }
    }
}

impl World {
    fn option(&mut self, at: usize, c: &mut Call) -> Outcome {
        answer(c, Ok(self.options.values[at]))
    }

    fn set_option(&mut self, at: usize, c: &mut Call) -> Outcome {
        (self.options.values[at], self.options.changed) = (c.int(0)?, true);
        Ok(true)
    }
}

impl Hash for World {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // The module and the map never change.
        let Self {
            module: _,
            map: _,
            rules: _,
            troops,
            parties,
            realm,
            travel,
            stage,
            smoke: _,
            book_skills,
            tally,
            player_troop,
            ui: _,
            cues: _,
            options: _,
            easel: _,
        } = self;
        (troops, parties, realm, travel, stage).hash(state);
        // Saved games of before the books and the tally have the same hash.
        if !book_skills.is_empty() {
            book_skills.hash(state);
        }
        if *tally != [0; 4] {
            tally.hash(state);
        }
        if *player_troop != PLAYER {
            player_troop.hash(state);
        }
    }
}

/// A script machine with a new campaign. `game_start` has not run yet.
pub fn campaign(module: Arc<Module>, seed: u64) -> Machine<World> {
    let text = |list: &[warhorn_formats::text::Named]| -> Vec<String> {
        list.iter().map(|s| decode(&s.text)).collect()
    };
    let program = Program::new(
        &module.scripts,
        text(&module.strings),
        text(&module.quick_strings),
        module.variables.len(),
    )
    .with_triggers(&module.simple_triggers, &module.triggers);
    Machine::new(Arc::new(program), World::new(module), seed)
}

/// Finds a record by its number.
fn record<'a, T>(list: &'a [T], id: i64, kind: &str) -> Result<&'a T, Fault> {
    let found = usize::try_from(id).ok().and_then(|i| list.get(i));
    found.ok_or_else(|| Fault(format!("there is no {kind} {id}")))
}

fn record_mut<'a, T>(list: &'a mut [T], id: i64, kind: &str) -> Result<&'a mut T, Fault> {
    let found = usize::try_from(id).ok().and_then(|i| list.get_mut(i));
    found.ok_or_else(|| Fault(format!("there is no {kind} {id}")))
}

/// Stores a result in the first argument. If there is none, stores zero and
/// passes the fault on.
fn answer(c: &mut Call, result: Result<i64, Fault>) -> Outcome {
    c.set(0, *result.as_ref().unwrap_or(&0))?;
    result.map(|_| true)
}

impl World {
    pub fn new(module: Arc<Module>) -> Self {
        Self {
            map: Map::new(module.map.as_ref()),
            rules: Rules::new(&module),
            troops: (module.troops.iter().enumerate())
                .map(|(number, t)| {
                    let mut troop = Troop::new(t, &module);
                    // The player spends their own at character creation.
                    if number as i64 != PLAYER {
                        troop.give_missing_points(number as i64, module.skills.len());
                    }
                    troop
                })
                .collect(),
            parties: module.parties.iter().map(|p| Some(Party::new(p))).collect(),
            realm: Realm::new(&module),
            travel: Travel::default(),
            stage: Stage::default(),
            smoke: Vec::new(),
            book_skills: Vec::new(),
            tally: [0; 4],
            player_troop: PLAYER,
            ui: Ui::default(),
            cues: Cues::default(),
            options: Options::default(),
            easel: tableaux::Easel::default(),
            module,
        }
    }

    pub fn troop(&self, id: i64) -> Result<&Troop, Fault> {
        record(&self.troops, id, "troop")
    }

    pub fn troop_mut(&mut self, id: i64) -> Result<&mut Troop, Fault> {
        record_mut(&mut self.troops, id, "troop")
    }

    /// Whether the player chooses what this troop wears: the player, and heroes
    /// who march with the player's party.
    pub fn player_dresses(&self, troop: i64) -> bool {
        let marches = |party: &Party| party.members.iter().any(|m| m.troop == troop);
        troop == PLAYER
            || self.troop(troop).is_ok_and(Troop::is_hero)
                && self.party(MAIN_PARTY).is_ok_and(marches)
    }

    pub fn party(&self, id: i64) -> Result<&Party, Fault> {
        let party = record(&self.parties, id, "party")?.as_ref();
        party.ok_or_else(|| Fault(format!("party {id} was removed")))
    }

    pub fn party_mut(&mut self, id: i64) -> Result<&mut Party, Fault> {
        let party = record_mut(&mut self.parties, id, "party")?.as_mut();
        party.ok_or_else(|| Fault(format!("party {id} was removed")))
    }
}

impl Host for World {
    fn find(opcode: u32) -> Option<Entry<Self>> {
        troops::find(opcode)
            .or_else(|| parties::find(opcode))
            .or_else(|| realm::find(opcode))
            .or_else(|| travel::find(opcode))
            .or_else(|| battles::find(opcode))
            .or_else(|| stage::find(opcode))
            .or_else(|| screens::find(opcode))
            .or_else(|| overlays::find(opcode))
            .or_else(|| cues::find(opcode))
            .or_else(|| tableaux::find(opcode))
            .or_else(|| camera::find(opcode))
            .or_else(|| spawns::find(opcode))
    }

    fn presses(&self) -> (u64, u64) {
        self.ui.keys.of_frame()
    }

    fn watch_presses(&mut self, window: Option<(u64, u64)>) {
        self.ui.keys.watch(window);
    }

    fn exists(&self, kind: Kind, id: i64) -> bool {
        let module = &self.module;
        let count = match kind {
            Kind::Troop => module.troops.len(),
            Kind::Party => return self.party(id).is_ok(),
            Kind::Faction => module.factions.len(),
            Kind::Scene => module.scenes.len(),
            Kind::PartyTemplate => module.party_templates.len(),
            Kind::Quest => module.quests.len(),
            Kind::Item => module.items.len(),
            Kind::SceneProp => self.stage.props.len(),
            Kind::Agent => self.stage.agents.len(),
            Kind::Player | Kind::Team => return id >= 0,
        };
        (0..count as i64).contains(&id)
    }

    fn next(&self, each: Each, last: Option<i64>, arguments: &[i64]) -> Option<i64> {
        if each != Each::Party {
            return self.stage.next(each, last, arguments);
        }
        (last.map_or(0, |l| l + 1)..self.parties.len() as i64).find(|&id| self.party(id).is_ok())
    }

    fn player_name(&self) -> String {
        self.troop(PLAYER)
            .map_or_else(|_| String::new(), |t| t.name.clone())
    }

    fn player_is_female(&self) -> bool {
        self.troop(PLAYER).is_ok_and(|t| t.skin() == 1)
    }

    fn first_hour(&self) -> f64 {
        realm::FIRST_HOUR as f64
    }

    fn set_hours(&mut self, hours: f64) {
        self.realm.hours = hours as i64;
    }
}
