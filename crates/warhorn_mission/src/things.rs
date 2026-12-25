//! Items that lie in the scene of a battle: who drops them, who takes them up,
//! and when they go. They are props of the scene to the scripts, see
//! [`Thing`]. Where a number was measured in the original, its constant says so
//! (`docs/specs/items.md`, section 8); the others are estimates.

use std::collections::VecDeque;

use bevy::math::{Quat, Vec3};
use warhorn_data::Module;
use warhorn_formats::text::Item;
use warhorn_script::Position;
use warhorn_world::agents::ARMS;
use warhorn_world::modifiers::{self, modified};
use warhorn_world::stage::{Lay, Thing};

use crate::battle::gear::Gear;
use crate::battle::moves::Style;
use crate::battle::{Act, Dropped, Event, Fighter};
use crate::fight::Fight;
use crate::outfit::{self, kind};
use crate::props::{Campaign, from_bevy, standing};

/// Item flag of what is not picked up from the ground.
const NOT_PICKED_UP: i64 = 0x20_0000_0000;
/// Meters along the ground up to which something can be taken up (measured:
/// 2.5 m, not at 3 m), and up or down (an estimate).
pub const REACH: f32 = 2.5;
const REACH_UP: f32 = 1.5;
/// Meters along the ground from which the name of a thing that is looked at
/// shows. Measured: still at 5 m.
pub const NAMED: f32 = 5.0;
/// How near to a thing the look has to pass, in meters. An estimate.
const LOOKED_AT: f32 = 0.5;
/// How far from the feet the ammunition of a dropped bow lies. Measured: about
/// 1 m, each quiver in another direction.
const QUIVERS_ASIDE: f32 = 1.0;
/// Seconds after the deadly hit until the things of the fallen lie on the
/// ground. Measured: 2.6 to 6.5 s, mostly 3.1.
pub const FALLS: f32 = 3.1;
/// Arrows, bolts and thrown weapons that stay where they stick. The oldest
/// ones vanish first.
const STUCK: usize = 300;
/// Seconds after which things on the ground go, if `module.ini` does not say.
const PRUNE: f32 = 180.0;
/// Seconds between the looks for old things.
const SWEEPS: f32 = 1.0;

/// Where the right hand, the left hand and the shield of a body are.
pub(crate) type Hands = [Vec3; 3];
/// What is kept of the things of a battle beside the scene.
#[derive(Default)]
pub(crate) struct Things {
    /// Seconds until the old things are swept away.
    clock: f32,
    /// Those who have gone down, and when their things fall.
    falling: Vec<(f32, usize)>,
    /// The numbers of the missiles that stick, the oldest first.
    arrows: VecDeque<usize>,
    /// The modifiers of pieces that fighters have taken up, by fighter and
    /// item.
    pub(crate) modifiers: Vec<(usize, i64, i64)>,
}

/// Whether an item can be taken up into the slots of a fighter at all.
pub fn can_be_taken(item: &Item) -> bool {
    let fits = matches!(
        kind(item),
        outfit::ONE_HANDED
            | outfit::TWO_HANDED
            | outfit::POLEARM
            | outfit::ARROWS
            | outfit::BOLTS
            | outfit::SHIELD
            | outfit::BOW
            | outfit::CROSSBOW
            | outfit::THROWN
    );
    fits && item.flags & NOT_PICKED_UP == 0
}

/// Whether something that has flown stays and can be taken up. A stone leaves
/// nothing behind.
fn leaves_something(module: &Module, item: i64) -> bool {
    let found = usize::try_from(item).ok().and_then(|i| module.items.get(i));
    found.is_some_and(|found| {
        let weapon = crate::battle::gear::Weapon::new(item, found);
        can_be_taken(found) && weapon.is_none_or(|w| w.shooting != Style::Stone)
    })
}

/// The place of a fighter if they can take something up: a free one of the four
/// slots. With all of them taken the original offers nothing.
fn free_slot(campaign: &Campaign, index: usize) -> Option<usize> {
    let agent = campaign.0.host.stage.agents.get(index)?;
    agent.slots[..ARMS].iter().position(|s| *s < 0)
}

/// Whether someone can do anything with their hands now.
fn can_handle(fighter: &Fighter) -> bool {
    let busy = matches!(fighter.act, Act::Reels | Act::Fallen { .. });
    fighter.is_up() && !fighter.is_horse() && !busy
}

impl Fight {
    /// The things that someone could take up, if near enough: their numbers,
    /// their places and how far along the ground and up or down they are.
    fn offered<'a>(
        &'a self,
        campaign: &'a Campaign,
        module: &'a Module,
        index: usize,
    ) -> impl Iterator<Item = (usize, Vec3, f32, f32)> + 'a {
        let me = self.battle.fighters.get(index).filter(|f| can_handle(f));
        let me = me.filter(|_| free_slot(campaign, index).is_some());
        me.into_iter().flat_map(move |me| {
            (campaign.0.host.stage.things()).filter_map(move |(number, prop, thing)| {
                let item = usize::try_from(thing.item).ok();
                let item = item.and_then(|i| module.items.get(i));
                if !prop.visible || !item.is_some_and(can_be_taken) {
                    return None;
                }
                let place = warhorn_render::to_bevy_vec(prop.position.origin);
                let way = place - me.feet;
                Some((number, place, way.with_y(0.0).length(), way.y.abs()))
            })
        })
    }

    /// The thing that someone looks at, from `from` along `toward`, and whether
    /// it is near enough to be taken up.
    pub fn thing_seen(
        &self,
        campaign: &Campaign,
        module: &Module,
        index: usize,
        from: Vec3,
        toward: Vec3,
    ) -> Option<(usize, bool)> {
        let toward = toward.normalize_or_zero();
        (self.offered(campaign, module, index))
            .filter(|(.., flat, _)| *flat <= NAMED)
            .filter_map(|(number, place, flat, up)| {
                let along = (place - from).dot(toward);
                let off = (place - from - toward * along).length();
                (along > 0.0 && off <= LOOKED_AT).then_some((number, off, within(flat, up)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(number, _, near)| (number, near))
    }

    /// The nearest thing that someone can take up, wherever they look. For
    /// commands and tests.
    pub fn thing_in_reach(
        &self,
        campaign: &Campaign,
        module: &Module,
        index: usize,
    ) -> Option<usize> {
        (self.offered(campaign, module, index))
            .filter(|(.., flat, up)| within(*flat, *up))
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(number, ..)| number)
    }
    /// Lays an item down and has it shown.
    fn lay(
        &mut self,
        campaign: &mut Campaign,
        thing: Dropped,
        modifier: i64,
        lay: Lay,
        place: Position,
    ) {
        let stage = &mut campaign.0.host.stage;
        let thing = Thing {
            item: thing.item,
            modifier,
            left: thing.left,
            lay,
            since: stage.field.seconds,
        };
        let number = stage.lay(thing, place);
        stage.field.new_props.push(number);
    }

    /// The modifier of the piece of an item that a fighter has.
    fn modifier(&self, campaign: &Campaign, index: usize, item: i64) -> i64 {
        let found = (self.things.modifiers.iter().rev())
            .find(|(fighter, of, _)| *fighter == index && *of == item);
        if let Some(&(.., modifier)) = found {
            return modifier;
        }
        let stage = &campaign.0.host.stage;
        let troop = stage.agents.get(index).map_or(-1, |a| a.troop);
        let person = usize::try_from(troop).ok();
        let person = person.and_then(|t| campaign.0.host.troops.get(t));
        person.map_or(0, |p| modifiers::state_of(p, item))
    }

    /// Arrows and bolts of which several quivers are carried fall as several.
    fn quivers(
        &self,
        campaign: &Campaign,
        module: &Module,
        index: usize,
        piece: Dropped,
    ) -> Vec<Dropped> {
        let item = usize::try_from(piece.item).ok();
        let item = item.and_then(|i| module.items.get(i));
        let quiver = item.filter(|i| matches!(kind(i), outfit::ARROWS | outfit::BOLTS));
        let slots = (campaign.0.host.stage.agents.get(index)).map_or(0, |agent| {
            let same = |slot: &&i64| **slot == piece.item;
            agent.slots[..ARMS].iter().filter(same).count()
        });
        let (Some(quiver), Some(mut rest), 2..) = (quiver, piece.left, slots) else {
            return vec![piece];
        };
        let state = self.modifier(campaign, index, piece.item);
        let full = modified(module, quiver, state).stats[8].max(1);
        let mut out = Vec::new();
        for number in 0..slots {
            let most = if number + 1 < slots { full } else { rest };
            let left = rest.min(most);
            rest -= left;
            if left > 0 {
                out.push(Dropped {
                    left: Some(left),
                    ..piece
                });
            }
        }
        out
    }

    /// Lays on the ground what someone has let go of. `hands` are those of the
    /// fallen, whose things lie where they are; who drops something has it
    /// under the feet, and the ammunition a step away.
    fn scatter(
        &mut self,
        campaign: &mut Campaign,
        module: &Module,
        index: usize,
        pieces: &[Dropped],
        lay: Lay,
        hands: Option<Hands>,
    ) {
        let fighter = &self.battle.fighters[index];
        let (feet, yaw) = (fighter.feet, fighter.yaw);
        let pieces: Vec<Dropped> = (pieces.iter())
            .flat_map(|&piece| self.quivers(campaign, module, index, piece))
            .collect();
        let mut quivers = 0;
        for piece in pieces {
            let item = usize::try_from(piece.item).ok();
            let sort = item.and_then(|i| module.items.get(i)).map_or(0, kind);
            let ammunition = matches!(sort, outfit::ARROWS | outfit::BOLTS);
            let mut turn = yaw + (index % 7) as f32 * 0.4 - 1.0;
            let place = match hands {
                Some([right, left, shield]) => match sort {
                    outfit::SHIELD => shield,
                    outfit::BOW => left,
                    _ => right,
                },
                None if ammunition => {
                    quivers += 1;
                    turn = yaw + quivers as f32 * 2.4;
                    feet + Quat::from_rotation_y(turn) * Vec3::NEG_Z * QUIVERS_ASIDE
                }
                None => feet,
            };
            let modifier = self.modifier(campaign, index, piece.item);
            let mut place = standing(place.with_y(feet.y), turn);
            let stage = &campaign.0.host.stage;
            let [x, y, z] = place.origin;
            if let Some(ground) = stage.height(x, y) {
                // On a floor above the ground it stays where the feet are.
                if (z - ground).abs() < REACH_UP {
                    place.origin[2] = ground;
                }
            }
            self.lay(campaign, piece, modifier, lay, place);
        }
    }

    /// Lets the weapon in the hand fall, or the shield if there is none.
    /// Javelins cannot be let go, as in the original.
    pub fn drop_held(&mut self, campaign: &mut Campaign, module: &Module, index: usize) -> bool {
        let fighter = self.battle.fighters.get_mut(index);
        let Some(fighter) = fighter.filter(|f| can_handle(f) && !f.holds_javelins()) else {
            return false;
        };
        let pieces = if fighter.holds_weapon() {
            fighter.drop_weapon()
        } else {
            fighter.drop_shield().into_iter().collect()
        };
        let Some(&first) = pieces.first() else {
            return false;
        };
        self.scatter(campaign, module, index, &pieces, Lay::Dropped, None);
        self.settle(campaign, module, index);
        self.news.push(Event::Handled {
            fighter: index,
            dropped: Some(first.item),
            taken: None,
        });
        true
    }

    /// Takes up the thing with this number among the props. It goes into the
    /// first empty slot; a weapon is in the hand at once. Returns whether
    /// anything came of it.
    pub fn take_up(
        &mut self,
        campaign: &mut Campaign,
        module: &Module,
        index: usize,
        number: usize,
    ) -> bool {
        let stage = &campaign.0.host.stage;
        let found = stage.props.get(number).and_then(|p| p.thing);
        let Some(thing) = found else { return false };
        let item = usize::try_from(thing.item).ok();
        let Some(item) = item
            .and_then(|i| module.items.get(i))
            .filter(|i| can_be_taken(i))
        else {
            return false;
        };
        let Some(slot) = free_slot(campaign, index) else {
            return false;
        };
        let fighter = self.battle.fighters.get_mut(index);
        let Some(fighter) = fighter.filter(|f| can_handle(f)) else {
            return false;
        };
        let handled = Event::Handled {
            fighter: index,
            dropped: None,
            taken: Some(thing.item),
        };
        // An arrow or a javelin that has stuck joins those that are carried, if
        // they are not full. That this is so is an estimate: whether the
        // original offers them at all is not known.
        let ammunition = matches!(kind(item), outfit::ARROWS | outfit::BOLTS | outfit::THROWN);
        if thing.lay == Lay::Missile && ammunition {
            let count = thing.left.unwrap_or(1);
            if fighter.gear.refill(thing.item, count) >= count {
                campaign.0.host.stage.take(number);
                self.news.push(handled);
                return true;
            }
        }
        let modifier = thing.modifier;
        let gear = Gear::made_of(module, [].into_iter(), &[item], &|_| modifier);
        let stage = &mut campaign.0.host.stage;
        stage.agents[index].slots[slot] = thing.item;
        stage.take(number);
        self.things.modifiers.push((index, thing.item, modifier));
        fighter.take(gear, thing.left);
        // Like a weapon that a script has chosen, they keep it for a while.
        fighter.chosen = crate::fight::CHOSEN;
        self.stale.insert(index);
        self.news.push(handled);
        true
    }

    /// Takes out of the slots of an agent what its fighter no longer has, and
    /// has the body shown anew.
    fn settle(&mut self, campaign: &mut Campaign, module: &Module, index: usize) {
        let fighter = &self.battle.fighters[index];
        let gear = &fighter.gear;
        let mut arms: Vec<i64> = gear.weapons.iter().map(|w| w.base_item()).collect();
        arms.extend(gear.shield.iter().chain(&gear.spare).map(|s| s.item));
        let feeds = gear.ammunition.iter().flatten().chain(&gear.loose);
        let quivers: Vec<i64> = feeds.map(|f| f.item).collect();
        let Some(agent) = campaign.0.host.stage.agents.get_mut(index) else {
            return;
        };
        for slot in &mut agent.slots[..ARMS] {
            let item = usize::try_from(*slot).ok();
            let Some(item) = item.and_then(|i| module.items.get(i)) else {
                continue;
            };
            let stays = match kind(item) {
                outfit::ARROWS | outfit::BOLTS => quivers.contains(slot),
                _ => match arms.iter().position(|a| a == slot) {
                    Some(at) => {
                        arms.swap_remove(at);
                        true
                    }
                    None => false,
                },
            };
            if !stays {
                *slot = -1;
            }
        }
        self.stale.insert(index);
    }

    /// Notes who has just gone down: their things fall a while later.
    pub(crate) fn note_fallen(&mut self, campaign: &Campaign, events: &[Event]) {
        let due = campaign.0.host.stage.field.seconds + FALLS;
        for event in events {
            if let Event::Down { victim, .. } = *event
                && (self.battle.fighters.get(victim)).is_some_and(|f| !f.is_horse())
            {
                self.things.falling.push((due, victim));
            }
        }
    }

    /// What the fallen had in their hands goes to the ground, where `hands`
    /// says these are, if there is a body to say it.
    pub(crate) fn let_fall(
        &mut self,
        campaign: &mut Campaign,
        module: &Module,
        hands: impl Fn(&Fight, usize) -> Option<Hands>,
    ) {
        let now = campaign.0.host.stage.field.seconds;
        let due: Vec<usize> = (self.things.falling.iter())
            .filter(|(due, _)| *due <= now)
            .map(|&(_, victim)| victim)
            .collect();
        self.things.falling.retain(|(due, _)| *due > now);
        for victim in due {
            // Without a body the weapon lies a step ahead of them.
            let at = hands(self, victim).unwrap_or_else(|| {
                let fighter = &self.battle.fighters[victim];
                let ahead = fighter.feet + fighter.forward();
                [ahead, ahead, fighter.feet]
            });
            let pieces = self.battle.fighters[victim].disarm();
            if !pieces.is_empty() {
                // The scripts keep what the slots say of them.
                self.scatter(campaign, module, victim, &pieces, Lay::Body, Some(at));
                self.stale.insert(victim);
            }
        }
    }
    /// Something that has flown sticks in the ground or in a thing. Returns
    /// its number among the props if it can be taken up.
    pub(crate) fn stick(
        &mut self,
        campaign: &mut Campaign,
        module: &Module,
        item: i64,
        place: Vec3,
    ) -> Option<usize> {
        if !leaves_something(module, item) {
            return None;
        }
        let stage = &mut campaign.0.host.stage;
        let thing = Thing {
            item,
            modifier: 0,
            left: Some(1),
            lay: Lay::Missile,
            since: stage.field.seconds,
        };
        let position = Position {
            origin: from_bevy(place),
            ..Position::default()
        };
        // Whoever shows the battle shows it as it has flown.
        let number = stage.lay(thing, position);
        self.things.arrows.push_back(number);
        while self.things.arrows.len() > STUCK {
            let oldest = self.things.arrows.pop_front();
            if let Some(oldest) = oldest
                && (stage.props.get(oldest).and_then(|p| p.thing))
                    .is_some_and(|t| t.lay == Lay::Missile)
            {
                stage.take(oldest);
            }
        }
        Some(number)
    }

    /// Once in a while old things go.
    pub(crate) fn tidy(&mut self, campaign: &mut Campaign, module: &Module, seconds: f32) {
        self.things.clock -= seconds;
        if self.things.clock > 0.0 {
            return;
        }
        self.things.clock = SWEEPS;
        let prune = module.ini.get("mission_object_prune_time");
        let prune = prune.and_then(|v| v.parse::<f32>().ok()).unwrap_or(PRUNE);
        let stage = &mut campaign.0.host.stage;
        let now = stage.field.seconds;
        let old: Vec<usize> = (stage.things())
            .filter(|(.., thing)| thing.lay.goes() && is_pruned(thing.since, now, prune))
            .map(|(number, ..)| number)
            .collect();
        for number in old {
            stage.take(number);
        }
    }
}

/// Whether what lies so far along the ground and up or down can be taken up.
fn within(flat: f32, up: f32) -> bool {
    // What rounding may add.
    flat <= REACH + 0.005 && up <= REACH_UP
}
/// Whether what has lain since then is gone now; 0 seconds keep it.
fn is_pruned(since: f32, now: f32, prune: f32) -> bool {
    prune > 0.0 && now - since >= prune
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_lies_goes_after_a_while() {
        assert!(is_pruned(10.0, 190.0, 180.0));
        assert!(!is_pruned(10.0, 189.0, 180.0));
        // Where nothing goes.
        assert!(!is_pruned(10.0, 1000.0, 0.0));
    }
}
