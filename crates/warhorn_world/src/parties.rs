//! Parties on the campaign map.

use warhorn_data::Module;
use warhorn_formats::text::{PartyTemplate, decode};
use warhorn_script::{
    Call, Entry, Fault, Kind, OK, Outcome, Position, Random, done, expand, op, partial,
};

use crate::links::Goal;
use crate::realm::link_to;
use crate::travel::Course;
use crate::troops::level_boundary;
use crate::{MAIN_PARTY, NOBODY, World, answer, record, record_mut};

const DISABLED: i64 = 0x100;
const ICON: i64 = 0xff;
/// Marks a stack as prisoners.
const PRISONER: i64 = 1;
/// More than any party can have.
pub(crate) const UNLIMITED: i64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stack {
    pub troop: i64,
    pub count: i64,
    pub wounded: i64,
    /// Experience that has not led to an upgrade yet.
    pub experience: i64,
}

/// The orders of a party.
#[derive(Debug, Clone, Hash)]
pub struct Ai {
    pub behavior: i64,
    pub object: i64,
    pub target: Position,
    pub patrol_radius: i64,
    pub initiative: i64,
    pub aggressiveness: i64,
    pub courage: i64,
    pub helpfulness: i64,
    pub bandit_attraction: i64,
}

#[derive(Debug, Clone, Hash)]
pub struct Party {
    pub name: String,
    pub extra_text: String,
    pub flags: i64,
    pub template: i64,
    pub faction: i64,
    pub position: Position,
    pub members: Vec<Stack>,
    pub prisoners: Vec<Stack>,
    pub attached_to: i64,
    pub ai: Ai,
    pub course: Course,
    pub morale: i64,
    pub marshall: bool,
    pub banner: i64,
    pub gold: i64,
}

pub fn count(stacks: &[Stack]) -> i64 {
    stacks.iter().map(|s| s.count).sum()
}

pub(crate) fn add(stacks: &mut Vec<Stack>, troop: i64, count: i64) {
    if count <= 0 {
        return;
    }
    match stacks.iter_mut().find(|s| s.troop == troop) {
        Some(stack) => stack.count += count,
        None => stacks.push(Stack {
            troop,
            count,
            wounded: 0,
            experience: 0,
        }),
    }
}

/// Returns how many were there to remove.
pub(crate) fn remove(stacks: &mut Vec<Stack>, troop: i64, count: i64) -> i64 {
    let Some(at) = stacks.iter().position(|s| s.troop == troop) else {
        return 0;
    };
    let stack = &mut stacks[at];
    let removed = count.clamp(0, stack.count);
    stack.count -= removed;
    stack.wounded = stack.wounded.min(stack.count);
    if stack.count == 0 {
        stacks.remove(at);
    }
    removed
}

/// Takes one soldier away who is not wounded.
pub(crate) fn remove_healthy(stacks: &mut Vec<Stack>, troop: i64) {
    if let Some(at) = (stacks.iter()).position(|s| s.troop == troop && s.count > s.wounded) {
        stacks[at].count -= 1;
        if stacks[at].count == 0 {
            stacks.remove(at);
        }
    }
}

/// What a soldier needs to learn for an upgrade. The same rule as Native's own
/// script `game_get_upgrade_xp`.
pub(crate) fn upgrade_experience(level: i64) -> i64 {
    level_boundary(level + 3) * 6 / 1000 + 30
}

/// Courage and aggressiveness from the personality of a party.
fn personality(value: i64) -> (i64, i64) {
    (value & 0xf, value >> 4 & 0xf)
}

/// The morale of a party that no script has set. An estimate: the parties of
/// the experiments that did not set it went as fast as with 70, see
/// `docs/specs/world-map.md`.
const FIRST_MORALE: i64 = 70;
impl Party {
    /// How many soldiers there are, the wounded too.
    pub fn size(&self) -> i64 {
        count(&self.members)
    }

    pub fn new(party: &warhorn_formats::text::Party) -> Self {
        let [
            flags,
            _menu,
            template,
            faction,
            character,
            _,
            behavior,
            object,
            _,
        ] = party.values;
        let position = Position::at(party.positions[0], party.positions[1]);
        let mut out = Self::empty(decode(&party.name), flags, template, faction, character);
        out.position = position;
        out.ai.behavior = behavior;
        out.ai.object = object;
        out.ai.target = Position::at(party.positions[2], party.positions[3]);
        for stack in &party.stacks {
            let stacks = if stack.flags & PRISONER != 0 {
                &mut out.prisoners
            } else {
                &mut out.members
            };
            stacks.push(Stack {
                troop: stack.troop,
                count: stack.count,
                wounded: stack.wounded,
                experience: 0,
            });
        }
        out
    }

    fn empty(name: String, flags: i64, template: i64, faction: i64, character: i64) -> Self {
        let (courage, aggressiveness) = personality(character);
        Self {
            name,
            extra_text: String::new(),
            flags,
            template,
            faction,
            position: Position::default(),
            members: Vec::new(),
            prisoners: Vec::new(),
            attached_to: NOBODY,
            ai: Ai {
                behavior: 0,
                object: 0,
                target: Position::default(),
                patrol_radius: 0,
                initiative: 100,
                aggressiveness,
                courage,
                helpfulness: 100,
                bandit_attraction: 0,
            },
            course: Course::default(),
            morale: FIRST_MORALE,
            marshall: false,
            banner: 0,
            gold: 0,
        }
    }

    /// Adds random numbers of the troops of a template. `limits` are the
    /// percents between which the size is drawn.
    fn reinforce(
        &mut self,
        template: &PartyTemplate,
        limits: [i64; 2],
        captured: bool,
        random: &mut Random,
    ) {
        for &[troop, min, max, flags] in &template.stacks {
            let percent = random.range(limits[0], limits[1].max(limits[0]) + 1);
            let count = min + ((max - min) * percent + 50) / 100;
            if (flags & PRISONER != 0) != captured {
                add(&mut self.prisoners, troop, count);
            } else {
                add(&mut self.members, troop, count);
            }
        }
    }
}

impl World {
    pub fn is_active(&self, id: i64) -> bool {
        self.party(id).is_ok_and(|p| p.flags & DISABLED == 0)
    }

    /// Brings a party back that was disabled, if there is one.
    pub fn enable(&mut self, id: i64) {
        if let Ok(party) = self.party_mut(id) {
            party.flags &= !DISABLED;
        }
    }

    fn template(module: &Module, id: i64) -> Result<&PartyTemplate, Fault> {
        record(&module.party_templates, id, "party template")
    }

    /// A position on the map, at the height of the ground.
    pub(crate) fn place(&self, [x, y]: [f32; 2]) -> Position {
        let mut position = Position::at(x, y);
        position.origin[2] = self.map.at(x, y).map_or(0.0, |(_, height)| height);
        position
    }

    /// A place near a party where another one can stand.
    fn near(&self, party: i64, radius: f32, random: &mut Random) -> Result<Position, Fault> {
        let [x, y, _] = self.party(party)?.position.origin;
        Ok(self.place(self.map.land([x, y], radius, random)))
    }

    fn spawn(&mut self, around: i64, template: i64, random: &mut Random) -> Result<i64, Fault> {
        let position = self.near(around, self.realm.spawn_radius as f32, random)?;
        let source = Self::template(&self.module, template)?;
        let name = decode(&source.name);
        let mut party = Party::empty(
            name,
            source.flags,
            template,
            source.faction,
            source.personality,
        );
        party.position = position;
        party.reinforce(source, self.realm.party_limits, false, random);
        self.parties.push(Some(party));
        Ok(self.parties.len() as i64 - 1)
    }

    /// Gives experience to all members and upgrades those who have enough.
    fn train(
        &mut self,
        party: i64,
        experience: i64,
        path: i64,
        random: &mut Random,
    ) -> Result<(), Fault> {
        let mut members = std::mem::take(&mut self.party_mut(party)?.members);
        let total = count(&members).max(1);
        for at in 0..members.len() {
            let stack = &mut members[at];
            let Ok(troop) = self.troop(stack.troop) else {
                continue;
            };
            let [first, second] = troop.upgrades;
            let next = match path {
                1 => first,
                2 if second > 0 => second,
                0 if second > 0 && random.range(0, 2) == 1 => second,
                _ => first,
            };
            if troop.is_hero() || next <= 0 {
                continue;
            }
            stack.experience += experience.saturating_mul(stack.count) / total;
            let cost = self.rules.upgrade_cost(upgrade_experience(troop.level));
            let upgraded = (stack.experience / cost).min(stack.count);
            stack.experience -= upgraded * cost;
            stack.count -= upgraded;
            stack.wounded = stack.wounded.min(stack.count);
            add(&mut members, next, upgraded);
        }
        members.retain(|s| s.count > 0);
        self.party_mut(party)?.members = members;
        Ok(())
    }

    /// Shares experience between the members of a party. Soldiers keep theirs
    /// until someone upgrades them. Not confirmed: who gets how much.
    pub(crate) fn teach(&mut self, party: i64, experience: i64) -> Result<(), Fault> {
        let members = &self.party(party)?.members;
        let share = experience / count(members).max(1);
        for at in 0..members.len() {
            self.teach_stack(party, at, share)?;
        }
        Ok(())
    }

    /// Gives experience to every soldier of a stack.
    pub(crate) fn teach_stack(&mut self, party: i64, at: usize, each: i64) -> Result<(), Fault> {
        let stack = record_mut(&mut self.party_mut(party)?.members, at as i64, "stack")?;
        stack.experience = stack.experience.saturating_add(each * stack.count);
        let troop = self.party(party)?.members[at].troop;
        if self.troop(troop)?.is_hero() {
            self.party_mut(party)?.members[at].experience = 0;
            let levels = self.rules.levels;
            self.troop_mut(troop)?.gain(each, levels);
        }
        Ok(())
    }

    /// How many more soldiers, or prisoners, a party may have.
    pub fn room(&self, party: i64, captives: bool) -> i64 {
        if party != MAIN_PARTY {
            return UNLIMITED;
        }
        let limit = self.realm.limits[usize::from(captives)];
        let size = self.party(party).map_or(0, |p| {
            count(if captives { &p.prisoners } else { &p.members })
        });
        (limit - size).max(0)
    }

    /// Moves the soldiers of one party to another one.
    fn merge(&mut self, from: i64, to: i64) -> Result<(), Fault> {
        let party = self.party_mut(from)?;
        let members = std::mem::take(&mut party.members);
        let prisoners = std::mem::take(&mut party.prisoners);
        let party = self.party_mut(to)?;
        for (stacks, target) in [
            (members, &mut party.members),
            (prisoners, &mut party.prisoners),
        ] {
            for stack in stacks {
                add(target, stack.troop, stack.count);
                if let Some(sum) = target.iter_mut().find(|s| s.troop == stack.troop) {
                    sum.wounded += stack.wounded;
                    sum.experience += stack.experience;
                }
            }
        }
        Ok(())
    }

    fn encountered(&self) -> i64 {
        self.travel.encounter.map_or(NOBODY, |e| e.party)
    }

    pub fn attached(&self, to: i64) -> impl Iterator<Item = i64> {
        let parties = self.parties.iter().enumerate();
        parties
            .filter(move |(_, p)| to >= 0 && p.as_ref().is_some_and(|p| p.attached_to == to))
            .map(|(id, _)| id as i64)
    }
}

/// Stores something about the party in the second argument.
fn about(w: &World, c: &mut Call, get: impl FnOnce(&Party) -> i64) -> Outcome {
    let value = c.int(1).and_then(|id| Ok(get(w.party(id)?)));
    answer(c, value)
}

/// Changes a party with the value of the second argument.
fn change(w: &mut World, c: &Call, change: impl FnOnce(&mut Party, i64)) -> Outcome {
    let value = c.int(1)?;
    change(w.party_mut(c.int(0)?)?, value);
    OK
}

/// Stores something about a stack.
fn stack(
    w: &World,
    c: &mut Call,
    stacks: impl FnOnce(&Party) -> &[Stack],
    get: impl FnOnce(&Stack) -> i64,
) -> Outcome {
    let value = w.party(c.int(1)?).and_then(|p| {
        // One of Native's own scripts leaves the number out.
        let stack = record(stacks(p), c.int_or(2, 0)?, "stack")?;
        Ok(get(stack))
    });
    answer(c, value)
}

fn of_troop(stacks: &[Stack], troop: i64) -> i64 {
    let stacks = stacks.iter().filter(|s| s.troop == troop);
    stacks.map(|s| s.count).sum()
}

fn members(party: &Party) -> &[Stack] {
    &party.members
}

fn prisoners(party: &Party) -> &[Stack] {
    &party.prisoners
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    parties(opcode)
        .or_else(|| stacks(opcode))
        .or_else(|| joining(opcode))
        .or_else(|| movement(opcode))
}

fn parties(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::party_is_active => done(|w, c| Ok(w.is_active(c.int(0)?))),
        op::set_spawn_radius => done(|w, c| {
            w.realm.spawn_radius = c.int(0)?;
            OK
        }),
        op::set_party_creation_random_limits => done(|w, c| {
            w.realm.party_limits = [c.int(0)?, c.int(1)?].map(|v| v.clamp(0, 100));
            OK
        }),
        // Not confirmed: whether ids of removed parties are used again.
        op::spawn_around_party => partial(|w, c| {
            let id = w.spawn(c.int(0)?, c.int(1)?, &mut c.state.random);
            c.state.registers[0] = *id.as_ref().unwrap_or(&NOBODY);
            id.map(|_| true)
        }),
        op::remove_party => done(|w, c| {
            let id = c.int(0)?;
            w.party(id)?;
            w.dismiss(id);
            c.state.slots.clear(warhorn_script::Kind::Party, id);
            OK
        }),
        op::disable_party => done(|w, c| {
            w.party_mut(c.int(0)?)?.flags |= DISABLED;
            OK
        }),
        op::enable_party => done(|w, c| {
            w.party_mut(c.int(0)?)?.flags &= !DISABLED;
            OK
        }),
        op::party_set_flags => done(|w, c| {
            let set = c.int(2)? != 0;
            change(w, c, |p, flags| {
                if set {
                    p.flags |= flags;
                } else {
                    p.flags &= !flags;
                }
            })
        }),
        op::party_set_name => done(|w, c| {
            let name = c.text(w, 1)?;
            w.party_mut(c.int(0)?)?.name = name;
            OK
        }),
        op::party_set_extra_text => done(|w, c| {
            let text = c.text(w, 1)?;
            w.party_mut(c.int(0)?)?.extra_text = text;
            OK
        }),
        op::party_get_template_id => done(|w, c| about(w, c, |p| p.template)),
        op::party_set_faction => done(|w, c| change(w, c, |p, v| p.faction = v)),
        op::store_faction_of_party => done(|w, c| about(w, c, |p| p.faction)),
        op::party_set_marshall => done(|w, c| change(w, c, |p, v| p.marshall = v != 0)),
        op::party_get_icon => done(|w, c| about(w, c, |p| p.flags & ICON)),
        op::party_set_icon => {
            done(|w, c| change(w, c, |p, v| p.flags = p.flags & !ICON | v & ICON))
        }
        op::party_set_banner_icon => done(|w, c| change(w, c, |p, v| p.banner = v)),
        op::party_get_morale => done(|w, c| about(w, c, |p| p.morale)),
        op::party_set_morale => done(|w, c| change(w, c, |p, v| p.morale = v.clamp(0, 100))),
        op::store_num_parties_of_template => done(|w, c| {
            let template = c.int(1)?;
            let found = (w.parties.iter().flatten()).filter(|p| p.template == template);
            answer(c, Ok(found.count() as i64))
        }),
        op::store_random_party_of_template => done(|w, c| {
            let template = c.int(1)?;
            let found: Vec<i64> = (0..w.parties.len() as i64)
                .filter(|&id| w.party(id).is_ok_and(|p| p.template == template))
                .collect();
            let at = c.state.random.range(0, found.len() as i64) as usize;
            answer(c, Ok(found.get(at).copied().unwrap_or(NOBODY)))?;
            Ok(!found.is_empty())
        }),
        op::store_random_party_in_range => done(|w, c| {
            let ids = c.int(1)?..c.int(2)?;
            let found: Vec<i64> = ids.filter(|&id| w.is_active(id)).collect();
            let at = c.state.random.range(0, found.len() as i64) as usize;
            answer(c, Ok(found.get(at).copied().unwrap_or(NOBODY)))
        }),
        op::str_store_party_name => done(store_name),
        // Links wait for the notes screen.
        op::str_store_party_name_link => done(|w, c| {
            store_name(w, c)?;
            link_to(c, |id| Goal::Note(Kind::Party, id))
        }),
        _ => return None,
    })
}

fn store_name(w: &mut World, c: &mut Call) -> Outcome {
    let text = expand(&w.party(c.int(1)?)?.name, c.state, w);
    c.set_text(0, text)?;
    OK
}

/// Adds soldiers or prisoners. Only force gets more into the party of the
/// player than it can hold.
fn bring(w: &mut World, c: &mut Call, captives: bool, by_force: bool) -> Outcome {
    let (party, troop, number) = (c.int(0)?, c.int(1)?, c.int(2)?);
    w.troop(troop)?;
    let room = if by_force {
        UNLIMITED
    } else {
        w.room(party, captives)
    };
    let number = number.min(room).max(0);
    let party = w.party_mut(party)?;
    let stacks = if captives {
        &mut party.prisoners
    } else {
        &mut party.members
    };
    add(stacks, troop, number);
    c.state.registers[0] = number;
    OK
}

fn stacks(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::party_get_num_companions => done(|w, c| about(w, c, |p| count(&p.members))),
        op::party_get_num_prisoners => done(|w, c| about(w, c, |p| count(&p.prisoners))),
        op::store_party_size => done(|w, c| {
            let party = c.int_or(1, MAIN_PARTY).and_then(|id| w.party(id));
            answer(c, party.map(|p| count(&p.members) + count(&p.prisoners)))
        }),
        op::store_party_size_wo_prisoners => done(|w, c| {
            let party = c.int_or(1, MAIN_PARTY).and_then(|id| w.party(id));
            answer(c, party.map(|p| count(&p.members)))
        }),
        op::party_count_members_of_type | op::party_count_companions_of_type => done(|w, c| {
            let troop = c.int(2)?;
            about(w, c, |p| of_troop(&p.members, troop))
        }),
        op::party_count_prisoners_of_type => done(|w, c| {
            let troop = c.int(2)?;
            about(w, c, |p| of_troop(&p.prisoners, troop))
        }),
        op::store_troop_count_companions => done(|w, c| {
            let (troop, party) = (c.int(1)?, c.int_or(2, MAIN_PARTY)?);
            answer(c, w.party(party).map(|p| of_troop(&p.members, troop)))
        }),
        op::store_troop_count_prisoners => done(|w, c| {
            let (troop, party) = (c.int(1)?, c.int_or(2, MAIN_PARTY)?);
            answer(c, w.party(party).map(|p| of_troop(&p.prisoners, troop)))
        }),
        op::party_get_num_companion_stacks => done(|w, c| about(w, c, |p| p.members.len() as i64)),
        op::party_get_num_prisoner_stacks => done(|w, c| about(w, c, |p| p.prisoners.len() as i64)),
        op::party_stack_get_troop_id => done(|w, c| {
            // Scripts ask for stack 0 without checking that it exists.
            if w.party(c.int(1)?).is_ok_and(|p| p.members.is_empty()) {
                return answer(c, Ok(NOBODY));
            }
            stack(w, c, members, |s| s.troop)
        }),
        op::party_stack_get_size => done(|w, c| stack(w, c, members, |s| s.count)),
        op::party_stack_get_num_wounded => done(|w, c| stack(w, c, members, |s| s.wounded)),
        op::party_prisoner_stack_get_troop_id => done(|w, c| stack(w, c, prisoners, |s| s.troop)),
        op::party_prisoner_stack_get_size => done(|w, c| stack(w, c, prisoners, |s| s.count)),
        op::party_add_members => done(|w, c| bring(w, c, false, false)),
        op::party_force_add_members => done(|w, c| bring(w, c, false, true)),
        op::party_add_prisoners => done(|w, c| bring(w, c, true, false)),
        op::party_force_add_prisoners => done(|w, c| bring(w, c, true, true)),
        op::party_add_leader => done(|w, c| {
            let (troop, number) = (c.int(1)?, c.int_or(2, 1)?);
            w.troop(troop)?;
            let members = &mut w.party_mut(c.int(0)?)?.members;
            add(members, troop, number);
            // The first stack leads the party.
            if let Some(at) = members.iter().position(|s| s.troop == troop) {
                members[..=at].rotate_right(1);
            }
            OK
        }),
        op::party_remove_members | op::party_remove_members_wounded_first => done(|w, c| {
            let (troop, number) = (c.int(1)?, c.int(2)?);
            let members = &mut w.party_mut(c.int(0)?)?.members;
            c.state.registers[0] = remove(members, troop, number);
            OK
        }),
        op::party_remove_prisoners => done(|w, c| {
            let (troop, number) = (c.int(1)?, c.int(2)?);
            let prisoners = &mut w.party_mut(c.int(0)?)?.prisoners;
            c.state.registers[0] = remove(prisoners, troop, number);
            OK
        }),
        op::party_wound_members => done(|w, c| {
            let (troop, number) = (c.int(1)?, c.int(2)?);
            let members = &mut w.party_mut(c.int(0)?)?.members;
            if let Some(stack) = members.iter_mut().find(|s| s.troop == troop) {
                stack.wounded = (stack.wounded + number).clamp(0, stack.count);
            }
            OK
        }),
        op::party_clear => done(|w, c| {
            let party = w.party_mut(c.int(0)?)?;
            party.members.clear();
            party.prisoners.clear();
            OK
        }),
        op::party_add_template => done(|w, c| {
            let (id, template) = (c.int(0)?, c.int(1)?);
            let captured = c.int_or(2, 0)? != 0;
            let module = std::sync::Arc::clone(&w.module);
            let template = World::template(&module, template)?;
            let limits = w.realm.party_limits;
            let party = w.party_mut(id)?;
            party.reinforce(template, limits, captured, &mut c.state.random);
            OK
        }),
        // Not confirmed: how the original shares experience between stacks.
        op::party_upgrade_with_xp => partial(|w, c| {
            let (party, experience, path) = (c.int(0)?, c.int(1)?, c.int_or(2, 0)?);
            w.train(party, experience, path, &mut c.state.random)?;
            OK
        }),
        // Not confirmed: whether parties attached to attached ones count.
        op::party_collect_attachments_to_party => partial(|w, c| {
            let (from, to) = (c.int(0)?, c.int(1)?);
            let sources: Vec<i64> = std::iter::once(from).chain(w.attached(from)).collect();
            let (mut members, mut prisoners) = (Vec::new(), Vec::new());
            for id in sources {
                let party = w.party(id)?;
                for stack in &party.members {
                    add(&mut members, stack.troop, stack.count);
                    if let Some(sum) = members.iter_mut().find(|s| s.troop == stack.troop) {
                        sum.wounded += stack.wounded;
                    }
                }
                for stack in &party.prisoners {
                    add(&mut prisoners, stack.troop, stack.count);
                }
            }
            let party = w.party_mut(to)?;
            (party.members, party.prisoners) = (members, prisoners);
            OK
        }),
        _ => return None,
    })
}

/// Joining the party of the player and leaving it.
fn joining(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::hero_can_join => done(|w, c| {
            let party = c.int_or(0, MAIN_PARTY)?;
            Ok(w.room(party, false) > 0)
        }),
        op::hero_can_join_as_prisoner => done(|w, c| {
            let party = c.int_or(0, MAIN_PARTY)?;
            Ok(w.room(party, true) > 0)
        }),
        op::troops_can_join => done(|w, c| {
            let number = c.int(0)?;
            Ok(w.room(MAIN_PARTY, false) >= number)
        }),
        op::party_can_join => done(|w, _| {
            let guests = count(&w.party(w.encountered())?.members);
            Ok(w.room(MAIN_PARTY, false) >= guests)
        }),
        op::party_can_join_party => done(|w, c| {
            let (guest, host) = (w.party(c.int(0)?)?, c.int(1)?);
            Ok(w.room(host, false) >= count(&guest.members)
                && w.room(host, true) >= count(&guest.prisoners))
        }),
        op::party_get_free_companions_capacity => done(|w, c| {
            let room = c.int(1).map(|id| w.room(id, false));
            answer(c, room)
        }),
        op::party_join => done(|w, _| {
            w.merge(w.encountered(), MAIN_PARTY)?;
            OK
        }),
        op::troop_join => done(|w, c| {
            let troop = c.int(0)?;
            w.troop(troop)?;
            add(&mut w.party_mut(MAIN_PARTY)?.members, troop, 1);
            OK
        }),
        op::remove_member_from_party => done(|w, c| {
            let (troop, party) = (c.int(0)?, c.int_or(1, MAIN_PARTY)?);
            remove(&mut w.party_mut(party)?.members, troop, 1);
            OK
        }),
        op::remove_troops_from_prisoners => done(|w, c| {
            let (troop, number) = (c.int(0)?, c.int(1)?);
            remove(&mut w.party_mut(MAIN_PARTY)?.prisoners, troop, number);
            OK
        }),
        // Not confirmed: that the new party goes where the player goes.
        op::add_companion_party => partial(|w, c| {
            let troop = c.int(0)?;
            let (name, faction) = (w.troop(troop)?.name.clone(), w.troop(troop)?.faction);
            let position = w.near(MAIN_PARTY, 1.0, &mut c.state.random)?;
            let mut party = Party::empty(name, 0, 0, faction, 0);
            party.position = position;
            party.ai.behavior = crate::travel::behavior::ESCORT_PARTY;
            party.ai.object = MAIN_PARTY;
            add(&mut party.members, troop, 1);
            w.parties.push(Some(party));
            c.state.registers[0] = w.parties.len() as i64 - 1;
            OK
        }),
        op::add_gold_to_party => done(|w, c| {
            let (gold, party) = (c.int(0)?, c.int(1)?);
            w.party_mut(party)?.gold += gold;
            OK
        }),
        op::party_add_xp => partial(|w, c| {
            let (party, experience) = (c.int(0)?, c.int(1)?);
            w.teach(party, experience)?;
            OK
        }),
        op::party_add_xp_to_stack => done(|w, c| {
            let (party, at, experience) = (c.int(0)?, c.int(1)?, c.int(2)?);
            let at = usize::try_from(at).unwrap_or(usize::MAX);
            let size = w.party(party)?.members.get(at).map_or(1, |s| s.count);
            w.teach_stack(party, at, experience / size.max(1))?;
            OK
        }),
        // How soldiers of the same kind look does not differ by their party.
        op::party_stack_get_troop_dna | op::party_prisoner_stack_get_troop_dna => {
            partial(|_, c| answer(c, Ok(0)))
        }
        op::store_num_regular_prisoners => done(|w, c| {
            let prisoners = &w.party(c.int_or(1, MAIN_PARTY)?)?.prisoners;
            let regular = prisoners
                .iter()
                .filter(|s| w.troop(s.troop).is_ok_and(|t| !t.is_hero()));
            let number = regular.map(|s| s.count).sum();
            answer(c, Ok(number))
        }),
        op::store_troop_kind_count => done(|w, c| {
            let troop = c.int(1)?;
            answer(c, w.party(MAIN_PARTY).map(|p| of_troop(&p.members, troop)))
        }),
        _ => return None,
    })
}

fn movement(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::party_get_position => done(|w, c| {
            let position = w.party(c.int(1)?)?.position;
            c.set_position(0, position)?;
            OK
        }),
        op::party_set_position => done(|w, c| {
            let [x, y, _] = c.position(1)?.origin;
            w.party_mut(c.int(0)?)?.position = w.place([x, y]);
            OK
        }),
        op::party_relocate_near_party => done(|w, c| {
            let radius = c.int(2)? as f32;
            let position = w.near(c.int(1)?, radius, &mut c.state.random)?;
            w.party_mut(c.int(0)?)?.position = position;
            OK
        }),
        op::party_get_current_terrain => done(|w, c| {
            let [x, y, _] = w.party(c.int(1)?)?.position.origin;
            let terrain = w.map.at(x, y).map_or(0, |(terrain, _)| terrain);
            answer(c, Ok(terrain))
        }),
        op::map_get_random_position_around_position | op::map_get_land_position_around_position => {
            done(|w, c| {
                let ([x, y, _], radius) = (c.position(1)?.origin, c.int(2)? as f32);
                let place = w.map.land([x, y], radius, &mut c.state.random);
                c.set_position(0, w.place(place))?;
                OK
            })
        }
        op::map_get_water_position_around_position => done(|w, c| {
            let ([x, y, _], radius) = (c.position(1)?.origin, c.int(2)? as f32);
            let Some(place) = w.map.water([x, y], radius, &mut c.state.random) else {
                return Ok(false);
            };
            c.set_position(0, w.place(place))?;
            OK
        }),
        op::store_distance_to_party_from_party => done(|w, c| {
            let from = w.party(c.int(1)?).map(|p| p.position);
            let to = w.party(c.int(2)?).map(|p| p.position);
            let distance = from.and_then(|from| {
                // Height does not count.
                let [mut from, mut to] = [from, to?];
                (from.origin[2], to.origin[2]) = (0.0, 0.0);
                Ok(from.distance(&to) as i64)
            });
            answer(c, distance)
        }),
        op::party_attach_to_party => done(|w, c| {
            let (id, to) = (c.int(0)?, c.int(1)?);
            let position = w.party(to)?.position;
            let party = w.party_mut(id)?;
            (party.attached_to, party.position) = (to, position);
            party.course.joined = false;
            OK
        }),
        op::party_detach => done(|w, c| {
            let party = w.party_mut(c.int(0)?)?;
            (party.attached_to, party.course.joined) = (NOBODY, false);
            OK
        }),
        op::party_get_attached_to => done(|w, c| about(w, c, |p| p.attached_to)),
        op::party_get_num_attached_parties => done(|w, c| {
            let attached = c.int(1).map(|id| w.attached(id).count() as i64);
            answer(c, attached)
        }),
        op::party_get_attached_party_with_rank => done(|w, c| {
            let (id, rank) = (c.int(1)?, c.int(2)?);
            let found = usize::try_from(rank)
                .ok()
                .and_then(|r| w.attached(id).nth(r));
            answer(c, Ok(found.unwrap_or(NOBODY)))
        }),
        op::party_set_ai_behavior => done(|w, c| change(w, c, |p, v| p.ai.behavior = v)),
        op::party_set_ai_object => done(|w, c| change(w, c, |p, v| p.ai.object = v)),
        op::party_set_ai_patrol_radius => done(|w, c| change(w, c, |p, v| p.ai.patrol_radius = v)),
        op::party_set_ai_initiative => done(|w, c| change(w, c, |p, v| p.ai.initiative = v)),
        op::party_get_ai_initiative => done(|w, c| about(w, c, |p| p.ai.initiative)),
        op::party_set_aggressiveness => done(|w, c| change(w, c, |p, v| p.ai.aggressiveness = v)),
        op::party_set_courage => done(|w, c| change(w, c, |p, v| p.ai.courage = v)),
        op::party_set_helpfulness => done(|w, c| change(w, c, |p, v| p.ai.helpfulness = v)),
        op::party_get_helpfulness => done(|w, c| about(w, c, |p| p.ai.helpfulness)),
        op::party_set_bandit_attraction => {
            done(|w, c| change(w, c, |p, v| p.ai.bandit_attraction = v))
        }
        op::party_set_ai_target_position => done(|w, c| {
            let position = c.position(1)?;
            w.party_mut(c.int(0)?)?.ai.target = position;
            OK
        }),
        op::party_get_ai_target_position => done(|w, c| {
            let position = w.party(c.int(1)?)?.ai.target;
            c.set_position(0, position)?;
            OK
        }),
        op::get_party_ai_behavior => done(|w, c| about(w, c, |p| p.ai.behavior)),
        op::get_party_ai_object => done(|w, c| about(w, c, |p| p.ai.object)),
        _ => return None,
    })
}
