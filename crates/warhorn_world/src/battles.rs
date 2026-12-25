//! Battles between parties on the map. The module decides how they go in its
//! script `game_event_simulate_battle`; the engine starts them, counts the
//! losses and ends them.

use warhorn_script::{Entry, Fault, Machine, OK, Random, done, op, partial};

use crate::parties::{Stack, add};
use crate::speed::strength;
use crate::travel::flag;
use crate::{MAIN_PARTY, NOBODY, World};

const STEPS_PER_HOUR: u64 = 8;
/// Steps between two rounds. Not confirmed.
const ROUND: u64 = STEPS_PER_HOUR;
/// Hours for which parties that fought leave others alone.
const PEACE: u64 = 3;
/// Of a hundred soldiers who fall, so many are only wounded. An estimate.
const WOUNDED: i64 = 35;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Battle {
    pub defender: i64,
    pub attacker: i64,
    pub start: u64,
    /// The step of the next round.
    pub next: u64,
}

/// Calls a script that the engine knows by name, if the module has it.
pub(crate) fn call(machine: &mut Machine<World>, name: &str, parameters: &[i64]) -> Option<i64> {
    machine.state.result = None;
    let script = machine.program.script(name)?;
    machine.call(script, parameters);
    machine.state.result.take()
}

/// Every battle that is due goes on for a round.
pub(crate) fn fight(machine: &mut Machine<World>) {
    let now = machine.host.travel.steps;
    for battle in machine.host.travel.battles.clone() {
        if battle.next > now {
            continue;
        }
        for other in &mut machine.host.travel.battles {
            if other.defender == battle.defender && other.attacker == battle.attacker {
                other.next = now + ROUND;
            }
        }
        let sides = [battle.defender, battle.attacker];
        let world = &machine.host;
        let is_on = sides.iter().all(|&id| world.is_active(id));
        let over = !is_on || call(machine, "game_event_simulate_battle", &sides) != Some(0);
        if over {
            machine.host.end_battle(&battle);
            call(machine, "game_event_battle_end", &sides);
        }
    }
}

impl World {
    /// A party attacks another one, or helps against it.
    pub(crate) fn engage(&mut self, attacker: i64, target: i64) {
        // Whoever is attached fights at the side of its host.
        let target = match self.party(target) {
            Ok(party) if party.attached_to != NOBODY => party.attached_to,
            _ => target,
        };
        let Ok(party) = self.party(target) else {
            return;
        };
        let (rival, place) = (party.course.opponent, party.position);
        if rival == NOBODY {
            for (id, opponent) in [(attacker, target), (target, attacker)] {
                if let Ok(party) = self.party_mut(id) {
                    party.course.opponent = opponent;
                    party.course.way.clear();
                }
            }
            self.travel.battles.push(Battle {
                defender: target,
                attacker,
                start: self.travel.steps,
                next: self.travel.steps + ROUND,
            });
        } else if rival != attacker && rival != MAIN_PARTY {
            // Enemies of the same party must also stand each other.
            let factions = self.party(attacker).and_then(|a| {
                let rival = self.party(rival)?;
                Ok((a.faction, rival.faction))
            });
            if factions.is_ok_and(|(a, b)| !self.hates(a, b)) {
                self.join(attacker, rival);
            } else if let Ok(party) = self.party_mut(attacker) {
                party.position = place;
            }
        }
    }

    /// A party takes the side of another one until the battle ends.
    fn join(&mut self, id: i64, side: i64) {
        let Ok(position) = self.party(side).map(|p| p.position) else {
            return;
        };
        if let Ok(party) = self.party_mut(id) {
            (party.attached_to, party.position) = (side, position);
            party.course.joined = true;
            party.course.way.clear();
        }
    }

    fn end_battle(&mut self, battle: &Battle) {
        self.travel
            .battles
            .retain(|b| [b.defender, b.attacker] != [battle.defender, battle.attacker]);
        let peace = self.travel.steps + PEACE * STEPS_PER_HOUR;
        // The attacker first: a party that wins does not lose its place.
        for side in [battle.attacker, battle.defender] {
            self.disband(side, peace);
        }
    }

    /// One side of a battle goes its ways. Those who lost everyone are gone.
    fn disband(&mut self, side: i64, peace: u64) {
        let group: Vec<i64> = std::iter::once(side).chain(self.attached(side)).collect();
        for id in group {
            let Ok(party) = self.party_mut(id) else {
                continue;
            };
            party.course.opponent = NOBODY;
            party.course.peace = peace;
            party.course.now = [party.ai.behavior, party.ai.object];
            if std::mem::take(&mut party.course.joined) {
                party.attached_to = NOBODY;
            }
            let is_empty = party.members.is_empty() && !party.has(flag::STATIC);
            let is_met = (self.travel.encounter).is_some_and(|e| e.party == id || e.second == id);
            if is_empty && id != MAIN_PARTY && !is_met {
                self.destroy(id, false);
            }
        }
    }

    /// Takes a party off the map that has lost everyone.
    pub(crate) fn destroy(&mut self, id: i64, by_player: bool) {
        if let Ok(party) = self.party(id) {
            let count = self.realm.destroyed.entry(party.template).or_default();
            count.0 += 1;
            count.1 += i64::from(by_player);
            self.dismiss(id);
        }
    }

    /// The two sides of the battle that the player is about to fight: those
    /// who defend and those who attack, each soldier with the party it belongs
    /// to. The second value is the side of the player.
    pub fn armies(&self) -> ([Vec<(i64, i64)>; 2], usize) {
        let mut leaders = [vec![NOBODY], vec![MAIN_PARTY]];
        let mut mine = 1;
        if let Some(met) = self.travel.encounter {
            if met.second != NOBODY {
                // Not confirmed: that the first party is always the defender.
                leaders = [vec![met.party], vec![met.second]];
                mine = usize::from(self.realm.mission.enemy == 0);
                leaders[mine].insert(0, MAIN_PARTY);
            } else {
                mine = usize::from(!met.is_attacker);
                leaders[1 - mine] = vec![met.party];
                leaders[mine] = vec![MAIN_PARTY];
            }
        }
        let armies = leaders.map(|leaders| {
            let groups = (leaders.iter())
                .flat_map(|&id| std::iter::once(id).chain(self.attached(id)))
                .collect::<Vec<_>>();
            self.line_up(&groups)
        });
        (armies, mine)
    }

    /// Everyone who can fight: the heroes first, then the soldiers of all the
    /// parties by turns, so that whoever comes later is not all of one party.
    pub fn line_up(&self, parties: &[i64]) -> Vec<(i64, i64)> {
        let mut out = Vec::new();
        let mut rows: Vec<Vec<(i64, i64)>> = Vec::new();
        for &id in parties {
            let Ok(party) = self.party(id) else { continue };
            let mut row = Vec::new();
            for stack in &party.members {
                let Ok(troop) = self.troop(stack.troop) else {
                    continue;
                };
                if troop.is_hero() {
                    out.extend((!self.is_wounded(stack.troop)).then_some((stack.troop, id)));
                } else {
                    let fit = (stack.count - stack.wounded).max(0) as usize;
                    row.extend(std::iter::repeat_n((stack.troop, id), fit));
                }
            }
            rows.push(row);
        }
        // The n-th of a hundred comes as early as the first of one.
        let mut soldiers: Vec<(usize, usize, (i64, i64))> = Vec::new();
        for (number, row) in rows.iter().enumerate() {
            for (at, soldier) in row.iter().enumerate() {
                soldiers.push((at * 10_000 / row.len(), number, *soldier));
            }
        }
        soldiers.sort_by_key(|(at, number, _)| (*at, *number));
        out.extend(soldiers.into_iter().map(|(_, _, soldier)| soldier));
        out
    }

    /// What someone learns from putting an enemy out of the fight. The rule of
    /// the original is not known; this is the one by which Native's script
    /// `party_give_xp_and_gold` counts the worth of an enemy.
    fn lesson(&self, victim: i64) -> i64 {
        let level = self.troop(victim).map_or(1, |t| t.level) + 10;
        level * level / 10
    }

    /// The agent `killer` has put `victim` out of the fight and learns from it.
    /// Only the party of the player keeps count.
    pub fn reward(&mut self, killer: i64, victim: i64, in_arena: bool) {
        let agents = &self.stage.agents;
        let agent = |id: i64| usize::try_from(id).ok().and_then(|i| agents.get(i));
        let (Some(a), Some(b)) = (agent(killer), agent(victim)) else {
            return;
        };
        let deserves = a.party == MAIN_PARTY && a.human && b.human;
        if !deserves || !self.stage.field.are_enemies(a.team, b.team) {
            return;
        }
        // Fights among teams of the arena kind teach a tenth.
        let (troop, mut experience) = (a.troop, self.lesson(b.troop));
        if in_arena {
            experience /= 10;
        }
        let is_hero = self.troop(troop).is_ok_and(|t| t.is_hero());
        if is_hero {
            let multiplier = self.rules.experience[usize::from(troop != crate::PLAYER)];
            let experience = (experience as f32 * multiplier) as i64;
            let levels = self.rules.levels;
            if let Ok(hero) = self.troop_mut(troop) {
                hero.gain(experience, levels);
            }
            if troop == crate::PLAYER {
                let text = format!("You got {experience} experience.");
                self.realm.say(text, None, false);
            }
        } else {
            let experience = (experience as f32 * self.rules.experience[2]) as i64;
            let members = self.party_mut(MAIN_PARTY).map(|p| &mut p.members);
            if let Ok(members) = members
                && let Some(stack) = members.iter_mut().find(|s| s.troop == troop)
            {
                stack.experience += experience;
            }
        }
    }

    /// The mission is over: whoever has fallen is missed in its party, and
    /// heroes keep their wounds. Nobody is really hurt in practice fights.
    pub fn conclude(&mut self, hurts: bool) {
        for agent in std::mem::take(&mut self.stage.agents) {
            if !agent.human || !hurts {
                continue;
            }
            let is_down = !agent.alive || agent.wounded;
            let is_hero = self.troop(agent.troop).is_ok_and(|t| t.is_hero());
            if is_hero && let Ok(hero) = self.troop_mut(agent.troop) {
                // Scripts may have helped someone up who had fallen.
                let health = agent.hit_points * 100 / agent.full_hit_points.max(1);
                hero.health = health.clamp(i64::from(!is_down), 100);
                let wounded = i64::from(self.is_wounded(agent.troop));
                let members = self.party_mut(agent.party).map(|p| &mut p.members);
                if let Ok(members) = members
                    && let Some(stack) = members.iter_mut().find(|s| s.troop == agent.troop)
                {
                    stack.wounded = wounded;
                }
                continue;
            }
            let Ok(party) = self.party_mut(agent.party) else {
                continue;
            };
            if !is_down {
                continue;
            }
            if agent.wounded {
                if let Some(stack) = party.members.iter_mut().find(|s| s.troop == agent.troop) {
                    stack.wounded = (stack.wounded + 1).min(stack.count);
                }
            } else {
                crate::parties::remove_healthy(&mut party.members, agent.troop);
            }
        }
    }

    /// Takes a party off the map.
    pub(crate) fn dismiss(&mut self, id: i64) {
        for other in self.attached(id).collect::<Vec<_>>() {
            if let Ok(party) = self.party_mut(other) {
                party.attached_to = NOBODY;
                party.course.joined = false;
            }
        }
        for party in self.parties.iter_mut().flatten() {
            if party.course.opponent == id {
                party.course.opponent = NOBODY;
            }
        }
        (self.travel.battles).retain(|b| b.defender != id && b.attacker != id);
        self.travel.seen.remove(&id);
        self.parties[id as usize] = None;
    }

    /// Soldiers of a party and those attached to it fall until `damage` is used
    /// up; each takes as much of it as they add to the strength of the party.
    fn lose(
        &mut self,
        party: i64,
        mut damage: f32,
        fallen: i64,
        random: &mut Random,
    ) -> Result<(), Fault> {
        let group: Vec<i64> = std::iter::once(party).chain(self.attached(party)).collect();
        let mut losses: Vec<Stack> = Vec::new();
        while damage > 0.0 {
            let healthy = |s: &Stack| (s.count - s.wounded).max(0);
            let mut total = 0;
            for &id in &group {
                total += self.party(id)?.members.iter().map(healthy).sum::<i64>();
            }
            if total == 0 {
                break;
            }
            let mut at = random.range(0, total);
            let mut found = None;
            'search: for &id in &group {
                for (index, stack) in self.party(id)?.members.iter().enumerate() {
                    at -= healthy(stack);
                    if at < 0 {
                        found = Some((id, index, stack.troop));
                        break 'search;
                    }
                }
            }
            let Some((id, index, troop)) = found else {
                break;
            };
            let cost = self.troop(troop).map_or(1.0, strength);
            // What is left may still fell someone.
            if damage < cost && random.unit() * cost >= damage {
                break;
            }
            damage -= cost;
            let is_hero = self.troop(troop).is_ok_and(|t| t.is_hero());
            if is_hero {
                self.troop_mut(troop)?.health = 0;
            }
            let survives = is_hero || random.range(0, 100) < WOUNDED;
            let members = &mut self.party_mut(id)?.members;
            if survives {
                members[index].wounded += 1;
                continue;
            }
            members[index].count -= 1;
            if members[index].count == 0 {
                members.remove(index);
            }
            add(&mut losses, troop, 1);
        }
        if let Ok(fallen) = self.party_mut(fallen) {
            fallen.members = losses;
            fallen.prisoners.clear();
        }
        Ok(())
    }

    /// Shares the members and prisoners of a party between another one and
    /// those attached to it.
    fn share(&mut self, from: i64, to: i64) -> Result<(), Fault> {
        let party = self.party_mut(from)?;
        let members = std::mem::take(&mut party.members);
        let prisoners = std::mem::take(&mut party.prisoners);
        let group: Vec<i64> = std::iter::once(to).chain(self.attached(to)).collect();
        let number = group.len() as i64;
        // Whoever comes first gets what cannot be divided.
        for (rank, &id) in group.iter().enumerate() {
            let part = |count: i64| (count + number - 1 - rank as i64) / number;
            let party = self.party_mut(id)?;
            for stack in &members {
                add(&mut party.members, stack.troop, part(stack.count));
            }
            for stack in &prisoners {
                add(&mut party.prisoners, stack.troop, part(stack.count));
            }
        }
        Ok(())
    }
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::party_get_battle_opponent => done(|w, c| {
            let opponent = w.party(c.int(1)?).and_then(|p| {
                if p.course.joined {
                    return Ok(w.party(p.attached_to)?.course.opponent);
                }
                Ok(p.course.opponent)
            });
            crate::answer(c, opponent)
        }),
        op::party_set_next_battle_simulation_time => done(|w, c| {
            let (id, hours) = (c.int(0)?, c.int(1)?.max(0) as u64);
            let next = w.travel.steps + hours * STEPS_PER_HOUR;
            let battles = w.travel.battles.iter_mut();
            for battle in battles.filter(|b| b.defender == id || b.attacker == id) {
                battle.next = next;
            }
            OK
        }),
        op::party_leave_cur_battle => done(|w, c| {
            let id = c.int(0)?;
            w.party(id)?;
            let found = |b: &&Battle| b.defender == id || b.attacker == id;
            match w.travel.battles.iter().find(found).cloned() {
                Some(battle) => w.end_battle(&battle),
                None => {
                    let party = w.party_mut(id)?;
                    if std::mem::take(&mut party.course.joined) {
                        party.attached_to = NOBODY;
                    }
                }
            }
            OK
        }),
        // The second argument is the side: that of the player, or one of the
        // two parties that the player has met.
        op::party_quick_attach_to_current_battle => done(|w, c| {
            let (id, side) = (c.int(0)?, c.int(1)?);
            let encounter = w.travel.encounter;
            let side = match (side, encounter) {
                (0, _) => MAIN_PARTY,
                (_, None) => return OK,
                (1, Some(e)) => e.party,
                (_, Some(e)) => e.second,
            };
            w.party(id)?;
            w.join(id, side);
            OK
        }),
        // Helpers go home. The player parts with the others when the menu
        // closes, so that scripts can still ask about them. Not confirmed.
        op::end_current_battle => partial(|w, _| {
            let sides = w
                .travel
                .encounter
                .map_or([NOBODY; 2], |e| [e.party, e.second]);
            for side in [sides[0], sides[1], MAIN_PARTY] {
                w.disband(side, 0);
            }
            OK
        }),
        // Not confirmed: how the original turns damage into losses.
        op::inflict_casualties_to_party_group => partial(|w, c| {
            let (party, damage, fallen) = (c.int(0)?, c.int(1)?, c.int(2)?);
            w.lose(party, damage as f32, fallen, &mut c.state.random)?;
            OK
        }),
        op::distribute_party_among_party_group => partial(|w, c| {
            let (from, to) = (c.int(0)?, c.int(1)?);
            w.share(from, to)?;
            OK
        }),
        _ => return None,
    })
}
