//! Factions, quests, time, notes, messages and what the player sees next.

use std::collections::{BTreeMap, BTreeSet};

use warhorn_data::Module;
use warhorn_formats::text::decode;
use warhorn_script::{Call, Entry, Kind, OK, Outcome, done, expand, op, partial};

use crate::links::{Goal, link};
use crate::{World, answer, record, record_mut};

const HOURS_PER_DAY: i64 = 24;
/// A campaign begins at six in the morning, and its clock starts there too.
pub const FIRST_HOUR: i64 = 6;
/// Messages are kept for whoever shows them, but not without end.
const MESSAGES: usize = 1000;
/// So many of the oldest messages are forgotten at once when there is no room
/// for more.
pub const FORGOTTEN: usize = MESSAGES / 10;
/// Relations are fractions in the files and percents in scripts.
const FULL_RELATION: f32 = 100.0;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Message {
    pub text: String,
    /// 0xRRGGBB, or `None` for the usual color.
    pub color: Option<i64>,
    /// Whether it stays in the game log.
    pub logged: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Quest {
    pub active: bool,
    pub succeeded: bool,
    pub failed: bool,
    pub concluded: bool,
    /// Whether it was ever completed.
    pub finished: bool,
    /// The troop that gave it.
    pub giver: i64,
    /// The name and the text of the quest as they were when it was given.
    pub title: String,
    pub text: String,
}

/// Pages of the notes screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Notes {
    /// The pages that scripts have made available.
    pub shown: BTreeSet<(Kind, i64)>,
    /// Text by kind, record and line; and whether it goes out of date.
    pub lines: BTreeMap<(Kind, i64, i64), (String, bool)>,
    pub pictures: BTreeMap<(Kind, i64), i64>,
}

/// What those wear who come at a place of a mission template.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Dress {
    /// The kinds of equipment that they leave behind.
    pub flags: Option<i64>,
    /// What they wear instead.
    pub items: Option<Vec<i64>>,
}

/// What the next mission will be.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Mission {
    pub scene: Option<i64>,
    pub template: Option<i64>,
    pub entry: i64,
    /// The scene that scripts are filling with visitors.
    pub site: i64,
    /// Troops by scene and spawn record.
    pub visitors: BTreeMap<(i64, i64), Vec<i64>>,
    /// Whether scripts asked to start it.
    pub requested: bool,
    /// Whether the two sides fight, and whether the parties of the encounter
    /// take part.
    pub is_battle: bool,
    /// Which of the two parties that the player has met is the enemy.
    pub enemy: i64,
    /// How much better the player's side is led. Not used yet.
    pub advantage: i64,
    /// Changes to mission templates, by template and spawn record.
    pub dress: BTreeMap<(i64, i64), Dress>,
}

impl Mission {
    /// Forgets the last mission, but not the changes to the templates.
    pub fn clear(&mut self) {
        *self = Self {
            dress: std::mem::take(&mut self.dress),
            ..Self::default()
        };
    }
}

#[derive(Debug, Clone, Hash)]
pub struct Realm {
    /// Whole hours that the clock of the campaign shows; zero until time begins
    /// to pass.
    pub hours: i64,
    /// Percents, by both factions.
    pub relations: Vec<Vec<i64>>,
    pub faction_names: Vec<String>,
    pub faction_colors: Vec<i64>,
    pub quests: Vec<Quest>,
    pub notes: Notes,
    pub messages: Vec<Message>,
    pub hides_messages: bool,
    pub mission: Mission,
    pub menu: Option<i64>,
    /// How likely each item is to appear in a shop, in percent of its usual
    /// abundance.
    pub probabilities: Vec<i64>,
    pub merchandise_quality: i64,
    pub achievements: BTreeSet<i64>,
    /// Numbers that achievements count.
    pub statistics: BTreeMap<(i64, i64), i64>,
    /// Percents of the usual price, by item.
    pub price_rates: BTreeMap<i64, i64>,
    /// Parties that were destroyed, by template: all, and by the player.
    pub destroyed: BTreeMap<i64, (i64, i64)>,
    /// How many soldiers and how many prisoners the player may lead. The
    /// scripts of the module say so.
    pub limits: [i64; 2],
    pub(crate) spawn_radius: i64,
    pub(crate) party_limits: [i64; 2],
}

impl Realm {
    pub fn new(module: &Module) -> Self {
        let factions = &module.factions;
        let percent = |r: &f32| (r * FULL_RELATION).round() as i64;
        Self {
            hours: 0,
            relations: (factions.iter())
                .map(|f| f.relations.iter().map(percent).collect())
                .collect(),
            faction_names: factions.iter().map(|f| decode(&f.name)).collect(),
            faction_colors: factions.iter().map(|f| f.color).collect(),
            quests: vec![Quest::default(); module.quests.len()],
            notes: Notes::default(),
            messages: Vec::new(),
            hides_messages: false,
            mission: Mission::default(),
            menu: None,
            probabilities: vec![100; module.items.len()],
            merchandise_quality: 100,
            achievements: BTreeSet::new(),
            statistics: BTreeMap::new(),
            price_rates: BTreeMap::new(),
            destroyed: BTreeMap::new(),
            limits: [crate::parties::UNLIMITED; 2],
            spawn_radius: 0,
            party_limits: [0, 100],
        }
    }

    /// The hour of the day.
    pub fn time_of_day(&self) -> i64 {
        match self.hours {
            0 => FIRST_HOUR,
            hours => hours % HOURS_PER_DAY,
        }
    }

    pub fn is_night(&self) -> bool {
        // Measured by the speed of parties in the original.
        !(4..20).contains(&self.time_of_day())
    }

    pub fn say(&mut self, text: String, color: Option<i64>, logged: bool) {
        if self.hides_messages {
            return;
        }
        if self.messages.len() >= MESSAGES {
            self.messages.drain(..FORGOTTEN);
        }
        self.messages.push(Message {
            text,
            color,
            logged,
        });
    }
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    factions(opcode)
        .or_else(|| quests(opcode))
        .or_else(|| notes(opcode))
        .or_else(|| screens(opcode))
}

fn store_faction_name(w: &mut World, c: &mut Call) -> Outcome {
    let name = record(&w.realm.faction_names, c.int(1)?, "faction")?;
    let text = expand(name, c.state, w);
    c.set_text(0, text)?;
    OK
}

fn factions(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::set_relation => done(|w, c| {
            let (a, b, value) = (c.int(0)?, c.int(1)?, c.int(2)?.clamp(-100, 100));
            for (from, to) in [(a, b), (b, a)] {
                let relations = record_mut(&mut w.realm.relations, from, "faction")?;
                *record_mut(relations, to, "faction")? = value;
            }
            OK
        }),
        op::store_relation => done(|w, c| {
            let relations = record(&w.realm.relations, c.int(1)?, "faction");
            let value = relations.and_then(|r| record(r, c.int(2)?, "faction").copied());
            answer(c, value)
        }),
        op::faction_set_name => done(|w, c| {
            let name = c.text(w, 1)?;
            *record_mut(&mut w.realm.faction_names, c.int(0)?, "faction")? = name;
            OK
        }),
        op::faction_get_color => done(|w, c| {
            let color = record(&w.realm.faction_colors, c.int(1)?, "faction").copied();
            answer(c, color)
        }),
        op::faction_set_color => done(|w, c| {
            let color = c.int(1)?;
            *record_mut(&mut w.realm.faction_colors, c.int(0)?, "faction")? = color;
            OK
        }),
        op::str_store_faction_name => done(store_faction_name),
        op::str_store_faction_name_link => done(|w, c| {
            store_faction_name(w, c)?;
            link_to(c, |id| Goal::Note(Kind::Faction, id))
        }),
        op::store_current_hours => done(|w, c| {
            let hours = w.realm.hours;
            answer(c, Ok(hours))
        }),
        op::store_current_day => done(|w, c| {
            let days = w.realm.hours / HOURS_PER_DAY;
            answer(c, Ok(days))
        }),
        op::store_time_of_day => done(|w, c| {
            let hour = w.realm.time_of_day();
            answer(c, Ok(hour))
        }),
        op::is_currently_night => partial(|w, _| Ok(w.realm.is_night())),
        _ => return None,
    })
}

fn quest(w: &World, c: &Call, test: impl FnOnce(&Quest) -> bool) -> Outcome {
    Ok(test(record(&w.realm.quests, c.int(0)?, "quest")?))
}

/// The name and the text of a quest with what is in the registers now.
fn written(w: &World, c: &Call) -> Result<(String, String), warhorn_script::Fault> {
    let quest = record(&w.module.quests, c.int(0)?, "quest")?;
    let text = |t: &str| expand(&decode(t), c.state, w);
    Ok((text(&quest.name), text(&quest.description)))
}

fn change_quest(w: &mut World, c: &Call, change: impl FnOnce(&mut Quest)) -> Outcome {
    change(record_mut(&mut w.realm.quests, c.int(0)?, "quest")?);
    OK
}

fn quests(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::check_quest_active => done(|w, c| quest(w, c, |q| q.active)),
        op::check_quest_succeeded => done(|w, c| quest(w, c, |q| q.succeeded)),
        op::check_quest_failed => done(|w, c| quest(w, c, |q| q.failed)),
        op::check_quest_concluded => done(|w, c| quest(w, c, |q| q.concluded)),
        op::check_quest_finished => done(|w, c| quest(w, c, |q| q.finished)),
        op::start_quest => done(|w, c| {
            let giver = c.int_or(1, crate::NOBODY)?;
            let (title, text) = written(w, c)?;
            w.signal("snd_quest_taken");
            change_quest(w, c, |q| {
                let old = (std::mem::take(&mut q.title), std::mem::take(&mut q.text));
                // What was written down before the quest began is right.
                let is_written = !q.active && !old.0.is_empty();
                let (title, text) = if is_written { old } else { (title, text) };
                *q = Quest {
                    active: true,
                    finished: q.finished,
                    giver,
                    title,
                    text,
                    ..Quest::default()
                }
            })
        }),
        // Not confirmed: whether the original keeps the name too.
        op::setup_quest_text => partial(|w, c| {
            let (title, text) = written(w, c)?;
            change_quest(w, c, |q| (q.title, q.text) = (title, text))
        }),
        op::store_partner_quest => done(|w, c| {
            let partner = c.int_or(1, w.ui.partner.unwrap_or(crate::NOBODY))?;
            let quests = (0..).zip(&w.realm.quests);
            let mut given = quests.filter(|(_, q)| q.active && q.giver == partner);
            let quest = given.next().map_or(crate::NOBODY, |(id, _)| id);
            answer(c, Ok(quest))
        }),
        op::succeed_quest => done(|w, c| {
            w.signal("snd_quest_succeeded");
            change_quest(w, c, |q| {
                (q.succeeded, q.failed, q.concluded) = (true, false, true)
            })
        }),
        op::fail_quest => done(|w, c| {
            w.signal("snd_quest_failed");
            change_quest(w, c, |q| {
                (q.succeeded, q.failed, q.concluded) = (false, true, true)
            })
        }),
        op::conclude_quest => done(|w, c| {
            w.signal("snd_quest_concluded");
            change_quest(w, c, |q| q.concluded = true)
        }),
        op::complete_quest => done(|w, c| {
            w.signal("snd_quest_completed");
            change_quest(w, c, |q| {
                (q.active, q.finished) = (false, true);
                (q.title, q.text) = Default::default();
            })
        }),
        op::cancel_quest => done(|w, c| {
            w.signal("snd_quest_cancelled");
            change_quest(w, c, |q| {
                q.active = false;
                (q.title, q.text) = Default::default();
            })
        }),
        op::str_store_quest_name => partial(store_quest_name),
        op::str_store_quest_name_link => partial(|w, c| {
            store_quest_name(w, c)?;
            link_to(c, |id| Goal::Note(Kind::Quest, id))
        }),
        _ => return None,
    })
}

fn store_quest_name(w: &mut World, c: &mut Call) -> Outcome {
    let name = &record(&w.module.quests, c.int(1)?, "quest")?.name;
    let text = expand(&decode(name), c.state, w);
    c.set_text(0, text)?;
    OK
}

/// Makes the name that was just stored lead to its page of the notes.
pub(crate) fn link_to(c: &mut Call, goal: impl FnOnce(i64) -> Goal) -> Outcome {
    let name = &c.state.strings[c.register(0)?];
    let text = link(goal(c.int(1)?), name);
    c.set_text(0, text)?;
    OK
}

fn store_page_name(w: &mut World, c: &mut Call) -> Outcome {
    let name = &record(&w.module.info_pages, c.int(1)?, "page")?.name;
    let text = expand(&decode(name), c.state, w);
    c.set_text(0, text)?;
    OK
}

fn show_note(w: &mut World, c: &Call, kind: Kind) -> Outcome {
    let key = (kind, c.int(0)?);
    if c.int(1)? != 0 {
        w.realm.notes.shown.insert(key);
    } else {
        w.realm.notes.shown.remove(&key);
    }
    OK
}

fn note_picture(w: &mut World, c: &Call, kind: Kind) -> Outcome {
    (w.realm.notes.pictures).insert((kind, c.int(0)?), c.int(1)?);
    OK
}

fn note_text(w: &mut World, c: &Call, kind: Kind) -> Outcome {
    let line = (c.text(w, 2)?, c.int_or(3, 0)? != 0);
    (w.realm.notes.lines).insert((kind, c.int(0)?, c.int(1)?), line);
    OK
}

fn notes(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::str_store_info_page_name => done(store_page_name),
        op::str_store_info_page_name_link => done(|w, c| {
            store_page_name(w, c)?;
            link_to(c, Goal::Info)
        }),
        op::troop_set_note_available => done(|w, c| show_note(w, c, Kind::Troop)),
        op::faction_set_note_available => done(|w, c| show_note(w, c, Kind::Faction)),
        op::party_set_note_available => done(|w, c| show_note(w, c, Kind::Party)),
        op::quest_set_note_available => done(|w, c| show_note(w, c, Kind::Quest)),
        op::add_troop_note_tableau_mesh => done(|w, c| note_picture(w, c, Kind::Troop)),
        op::add_faction_note_tableau_mesh => done(|w, c| note_picture(w, c, Kind::Faction)),
        op::add_party_note_tableau_mesh => done(|w, c| note_picture(w, c, Kind::Party)),
        op::add_quest_note_tableau_mesh => done(|w, c| note_picture(w, c, Kind::Quest)),
        op::add_troop_note_from_sreg => done(|w, c| note_text(w, c, Kind::Troop)),
        op::add_faction_note_from_sreg => done(|w, c| note_text(w, c, Kind::Faction)),
        op::add_party_note_from_sreg => done(|w, c| note_text(w, c, Kind::Party)),
        op::add_quest_note_from_sreg => done(|w, c| note_text(w, c, Kind::Quest)),
        op::display_message => done(|w, c| say(w, c, false)),
        op::display_log_message => done(|w, c| say(w, c, true)),
        op::display_debug_message => done(|w, c| say(w, c, false)),
        op::set_show_messages => done(|w, c| {
            w.realm.hides_messages = c.int(0)? == 0;
            OK
        }),
        _ => return None,
    })
}

fn say(w: &mut World, c: &Call, logged: bool) -> Outcome {
    let color = if c.has(1) { Some(c.int(1)?) } else { None };
    let text = c.text(w, 0)?;
    w.realm.say(text, color, logged);
    OK
}

fn visit(w: &mut World, c: &Call, count: i64) -> Outcome {
    let (entry, troop) = (c.int(0)?, c.int(1)?);
    let mission = &mut w.realm.mission;
    let visitors = vec![troop; count.clamp(0, 10_000) as usize];
    mission.visitors.insert((mission.site, entry), visitors);
    OK
}

/// The date after so many days, by the calendar of Native.
fn date(days: i64) -> String {
    const MONTHS: [(&str, i64); 12] = [
        ("January", 31),
        ("February", 28),
        ("March", 31),
        ("April", 30),
        ("May", 31),
        ("June", 30),
        ("July", 31),
        ("August", 31),
        ("September", 30),
        ("October", 31),
        ("November", 30),
        ("December", 31),
    ];
    let (mut day, mut month, mut year) = (23 + days.max(0), 2, 1257);
    loop {
        let (name, length) = MONTHS[month];
        let length = length + i64::from(month == 1 && year % 4 == 0);
        if day <= length {
            return format!("{name} {day}, {year}");
        }
        day -= length;
        month += 1;
        if month == MONTHS.len() {
            (month, year) = (0, year + 1);
        }
    }
}

fn dress(w: &mut World, c: &Call, change: impl FnOnce(&mut Dress)) -> Outcome {
    let place = (c.int(0)?, c.int(1)?);
    change(w.realm.mission.dress.entry(place).or_default());
    OK
}

/// Requests that wait for a screen or a mission to carry them out.
fn screens(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::jump_to_menu => done(|w, c| {
            w.realm.menu = Some(c.int(0)?);
            OK
        }),
        op::modify_visitors_at_site => done(|w, c| {
            w.realm.mission.site = c.int(0)?;
            OK
        }),
        op::reset_visitors => done(|w, _| {
            let mission = &mut w.realm.mission;
            let site = mission.site;
            mission.visitors.retain(|(scene, _), _| *scene != site);
            OK
        }),
        op::set_party_battle_mode => done(|w, _| {
            w.realm.mission.is_battle = true;
            w.stage.field.peaceful = false;
            OK
        }),
        op::finish_party_battle_mode => done(|w, _| {
            w.realm.mission.is_battle = false;
            w.stage.field.peaceful = true;
            OK
        }),
        op::select_enemy => done(|w, c| {
            w.realm.mission.enemy = c.int(0)?;
            OK
        }),
        // Not confirmed: what the original does with it.
        op::set_battle_advantage => partial(|w, c| {
            w.realm.mission.advantage = c.int(0)?;
            OK
        }),
        op::mission_tpl_entry_set_override_flags => done(|w, c| {
            let flags = c.int(2)?;
            dress(w, c, |d| d.flags = Some(flags))
        }),
        op::mission_tpl_entry_clear_override_items => {
            done(|w, c| dress(w, c, |d| d.items = Some(Vec::new())))
        }
        op::mission_tpl_entry_add_override_item => done(|w, c| {
            let item = c.int(2)?;
            dress(w, c, |d| d.items.get_or_insert_default().push(item))
        }),
        // The third argument, the look of the visitor, is not used yet.
        op::set_visitor => partial(|w, c| visit(w, c, 1)),
        op::set_visitors => done(|w, c| {
            let count = c.int(2)?;
            visit(w, c, count)
        }),
        op::set_jump_mission => done(|w, c| {
            w.realm.mission.template = Some(c.int(0)?);
            OK
        }),
        op::set_jump_entry => done(|w, c| {
            w.realm.mission.entry = c.int(0)?;
            OK
        }),
        op::jump_to_scene => done(|w, c| {
            w.realm.mission.scene = Some(c.int(0)?);
            OK
        }),
        op::change_screen_mission => done(|w, _| {
            w.realm.mission.requested = true;
            OK
        }),
        // The relation bar of a conversation is not drawn.
        op::talk_info_set_relation_bar | op::talk_info_set_line | op::talk_info_show => {
            partial(|_, _| OK)
        }
        op::unlock_achievement => done(|w, c| {
            w.realm.achievements.insert(c.int(0)?);
            OK
        }),
        op::get_achievement_stat => done(|w, c| {
            let place = (c.int(1)?, c.int_or(2, 0)?);
            let value = w.realm.statistics.get(&place).copied();
            answer(c, Ok(value.unwrap_or(0)))
        }),
        op::set_achievement_stat => done(|w, c| {
            let place = (c.int(0)?, c.int(1)?);
            w.realm.statistics.insert(place, c.int(2)?);
            OK
        }),
        op::reset_price_rates => done(|w, _| {
            w.realm.price_rates.clear();
            OK
        }),
        op::set_price_rate_for_item => done(|w, c| {
            w.realm.price_rates.insert(c.int(0)?, c.int(1)?);
            OK
        }),
        op::store_num_parties_destroyed => done(|w, c| {
            let count = w.realm.destroyed.get(&c.int(1)?).map_or(0, |d| d.0);
            answer(c, Ok(count))
        }),
        op::store_num_parties_destroyed_by_player => done(|w, c| {
            let count = w.realm.destroyed.get(&c.int(1)?).map_or(0, |d| d.1);
            answer(c, Ok(count))
        }),
        op::str_store_date => partial(|_, c| {
            let day = date(c.int(1)? / HOURS_PER_DAY);
            c.set_text(0, day)?;
            OK
        }),
        op::is_trial_version | op::in_meta_mission => done(|_, _| Ok(false)),
        op::options_get_damage_to_player => done(|w, c| w.option(0, c)),
        op::options_get_damage_to_friends => done(|w, c| w.option(1, c)),
        op::options_get_combat_ai => done(|w, c| w.option(2, c)),
        op::options_get_campaign_ai => done(|w, c| w.option(3, c)),
        op::options_get_combat_speed => done(|w, c| w.option(4, c)),
        op::options_get_battle_size => done(|w, c| w.option(5, c)),
        op::options_set_damage_to_player => done(|w, c| w.set_option(0, c)),
        op::options_set_damage_to_friends => done(|w, c| w.set_option(1, c)),
        op::options_set_combat_ai => done(|w, c| w.set_option(2, c)),
        op::options_set_campaign_ai => done(|w, c| w.set_option(3, c)),
        op::options_set_combat_speed => done(|w, c| w.set_option(4, c)),
        op::options_set_battle_size => done(|w, c| w.set_option(5, c)),
        // How the original counts is not known; a hundred is the usual setting.
        op::get_average_game_difficulty => partial(|_, c| answer(c, Ok(100))),
        // Zero is the hardest setting.
        op::game_get_reduce_campaign_ai => done(|w, c| w.option(3, c)),
        op::game_in_multiplayer_mode => done(|_, _| Ok(false)),
        // Scripts of the scene ask before they do things for a network.
        op::multiplayer_is_server | op::multiplayer_is_dedicated_server => done(|_, _| Ok(false)),
        // Nobody is there to loop over.
        op::get_max_players => partial(|_, c| {
            c.set(0, 0)?;
            OK
        }),
        _ => return None,
    })
}
