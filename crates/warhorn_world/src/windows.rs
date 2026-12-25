//! What the player can do in the windows of the engine: inventories, trade,
//! the party, the character and the notes. Whoever draws them asks here what
//! is possible and what it costs.

use warhorn_formats::text::decode;
use warhorn_script::{Kind, Machine};

use crate::modifiers::modified;
use crate::parties::{Stack, add, count, remove, upgrade_experience};
use crate::travel::Order;
use crate::troops::{EQUIPMENT, fits};
use crate::{MAIN_PARTY, PLAYER, Slot, World, battles};

/// A window that a script or a key opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// Goods for money, with a merchant.
    Trade(i64),
    /// Taking things for nothing.
    Loot(i64),
    /// What the player and the companions carry.
    Bags(i64),
    /// The party of the player alone.
    Party,
    /// Soldiers and prisoners go from one party to another.
    Exchange {
        party: i64,
        /// Whether the leader of the other party may go too.
        with_leader: bool,
    },
    /// Soldiers go to another party, but not back.
    Give(i64),
    /// Prisoners for money.
    Captives,
    Character(i64),
    Notes(Option<(Kind, i64)>),
}

/// Stands for a troop in a [`Place`]: what is there will be left behind.
pub const DUMP: i64 = -2;

/// A place in the inventory of a troop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub troop: i64,
    pub slot: i64,
}

/// Which way a price goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deal {
    Buy,
    Sell,
}

/// What a script answers, or a number if the module does not have it.
fn ask(machine: &mut Machine<World>, script: &str, parameters: &[i64], usual: i64) -> i64 {
    battles::call(machine, script, parameters).unwrap_or(usual)
}

/// Asks the module how large the party of the player may be.
pub fn refresh(machine: &mut Machine<World>) {
    const SCRIPTS: [&str; 2] = [
        "game_get_party_companion_limit",
        "game_get_party_prisoner_limit",
    ];
    for (at, script) in SCRIPTS.iter().enumerate() {
        // Operations that run now need the answers of scripts later.
        let (result, registers) = (machine.state.result, machine.state.registers.clone());
        if let Some(limit) = battles::call(machine, script, &[]) {
            machine.host.realm.limits[at] = limit;
        }
        (machine.state.result, machine.state.registers) = (result, registers);
        // A module without the script may name numbers in `module.ini`.
        if machine.program.script(script).is_none()
            && let Some(limit) = machine.host.limit_of_the_leader(at == 1)
        {
            machine.host.realm.limits[at] = limit;
        }
    }
}

/// What a merchant asks for an item or pays for it.
pub fn price(machine: &mut Machine<World>, slot: Slot, deal: Deal) -> i64 {
    let script = match deal {
        Deal::Buy => "game_get_item_buy_price_factor",
        Deal::Sell => "game_get_item_sell_price_factor",
    };
    let factor = ask(machine, script, &[slot.item, slot.modifier], 100);
    (machine.host.price(slot) * factor / 100).max(1)
}

/// The first place where a troop could put an item: worn, if `wears`, or in
/// the bag.
fn free_place(world: &World, troop: i64, slot: Slot, wears: bool) -> Option<Place> {
    let owner = world.troop(troop).ok()?;
    let item = world.item(slot.item).ok()?;
    let is_free = |at: &i64| owner.slot(*at).is_ok_and(|s| s.is_none());
    if wears && owner.can_use(&modified(&world.module, item, slot.modifier)) {
        let mut places = (0..EQUIPMENT as i64).filter(|at| fits(item, *at as usize));
        if let Some(slot) = places.find(is_free) {
            return Some(Place { troop, slot });
        }
    }
    let first = EQUIPMENT as i64;
    let mut places = first..first + owner.capacity() as i64;
    places.find(is_free).map(|slot| Place { troop, slot })
}

/// What is wrong with putting an item into a place.
fn objection(world: &World, slot: Slot, place: Place) -> Option<String> {
    let at = usize::try_from(place.slot).ok()?;
    if at >= EQUIPMENT {
        return None;
    }
    let item = world.item(slot.item).ok()?;
    if !fits(item, at) {
        return Some("It does not belong there.".to_owned());
    }
    let owner = world.troop(place.troop).ok()?;
    let item = modified(&world.module, item, slot.modifier);
    (!owner.can_use(&item)).then(|| format!("{} cannot use it.", owner.name))
}

/// Puts what is in one place into another one, and the other way round.
pub fn swap(world: &mut World, from: Place, to: Place) -> Result<(), String> {
    let get = |world: &World, place: Place| {
        let slot = world.troop(place.troop).and_then(|t| t.slot(place.slot));
        slot.map_err(|e| e.0)
    };
    let (a, b) = (get(world, from)?, get(world, to)?);
    for (slot, place) in [(a, to), (b, from)] {
        if let Some(why) = slot.and_then(|s| objection(world, s, place)) {
            return Err(why);
        }
    }
    for (slot, place) in [(a, to), (b, from)] {
        let troop = world.troop_mut(place.troop).map_err(|e| e.0)?;
        *troop.slot_mut(place.slot).map_err(|e| e.0)? = slot;
    }
    Ok(())
}

/// What is in a place.
pub fn held(world: &World, place: Place) -> Option<Slot> {
    if place.troop == DUMP {
        let at = usize::try_from(place.slot).ok()?;
        return world.ui.dump.get(at).copied();
    }
    world.troop(place.troop).ok()?.slot(place.slot).ok()?
}

/// Buys or sells what is in a place. The other side is `with`.
pub fn trade(machine: &mut Machine<World>, from: Place, with: i64) -> Result<i64, String> {
    let Some(slot) = held(&machine.host, from) else {
        return Ok(0);
    };
    let deal = if from.troop == with {
        Deal::Buy
    } else {
        Deal::Sell
    };
    let price = price(machine, slot, deal);
    let (payer, receiver) = match deal {
        Deal::Buy => (PLAYER, with),
        Deal::Sell => (with, PLAYER),
    };
    let world = &mut machine.host;
    let gold = world.troop(payer).map_err(|e| e.0)?.gold;
    if gold < price {
        return Err(match deal {
            Deal::Buy => "You do not have enough money.",
            Deal::Sell => "The merchant does not have enough money.",
        }
        .to_owned());
    }
    let owner = if deal == Deal::Buy { PLAYER } else { with };
    let to = free_place(world, owner, slot, false).ok_or("There is no room for it.")?;
    swap(world, from, to)?;
    world.troop_mut(payer).map_err(|e| e.0)?.gold -= price;
    world.troop_mut(receiver).map_err(|e| e.0)?.gold += price;
    let event = match deal {
        Deal::Buy => "game_event_buy_item",
        Deal::Sell => "game_event_sell_item",
    };
    world.signal(match deal {
        Deal::Buy => "snd_money_paid",
        Deal::Sell => "snd_money_received",
    });
    battles::call(machine, event, &[slot.item, 0]);
    Ok(price)
}

/// Moves what is in a place to `troop`: an item that is worn into the bag, an
/// item from the bag to where it is worn, and whatever another one has into
/// the bag.
pub fn send(world: &mut World, from: Place, troop: i64) -> Result<(), String> {
    let Some(slot) = held(world, from) else {
        return Ok(());
    };
    let is_worn = from.slot < EQUIPMENT as i64;
    if from.troop == troop && !is_worn {
        let item = world.item(slot.item).map_err(|e| e.0)?;
        let owner = world.troop(troop).map_err(|e| e.0)?;
        let mut places = (0..EQUIPMENT as i64).filter(|at| fits(item, *at as usize));
        let first = places.clone().next().ok_or("It cannot be worn.")?;
        let empty = places.find(|at| owner.slot(*at).is_ok_and(|s| s.is_none()));
        let to = Place {
            troop,
            slot: empty.unwrap_or(first),
        };
        return swap(world, from, to);
    }
    let to = free_place(world, troop, slot, false).ok_or("There is no room for it.")?;
    swap(world, from, to)
}

/// Gives a companion something to wear or to fight with. Something else of
/// that kind comes back for it if there is no room.
pub fn hand(world: &mut World, from: Place, troop: i64) -> Result<(), String> {
    let Some(slot) = held(world, from) else {
        return Ok(());
    };
    let item = world.item(slot.item).map_err(|e| e.0)?;
    let owner = world.troop(troop).map_err(|e| e.0)?;
    let mut places = (0..EQUIPMENT as i64).filter(|at| fits(item, *at as usize));
    let first = places.clone().next().ok_or("It cannot be worn.")?;
    let empty = places.find(|at| owner.slot(*at).is_ok_and(|s| s.is_none()));
    let to = Place {
        troop,
        slot: empty.unwrap_or(first),
    };
    swap(world, from, to)
}

/// Puts what is in a place among the things that will be left behind.
pub fn drop_item(world: &mut World, from: Place) {
    if let Ok(troop) = world.troop_mut(from.troop)
        && let Ok(slot) = troop.slot_mut(from.slot)
        && let Some(item) = slot.take()
    {
        world.ui.dump.push(item);
    }
}

/// Takes one of those things back, into a place or wherever there is room.
/// What was in the place goes there instead.
pub fn pick_up(world: &mut World, at: i64, to: Option<Place>) -> Result<(), String> {
    let from = Place {
        troop: DUMP,
        slot: at,
    };
    let Some(slot) = held(world, from) else {
        return Ok(());
    };
    let to = match to {
        Some(place) => place,
        None => free_place(world, PLAYER, slot, false).ok_or("There is no room for it.")?,
    };
    if let Some(why) = objection(world, slot, to) {
        return Err(why);
    }
    let owner = world.troop_mut(to.troop).map_err(|e| e.0)?;
    let before = owner.slot_mut(to.slot).map_err(|e| e.0)?.replace(slot);
    world.ui.dump.remove(at as usize);
    world.ui.dump.extend(before);
    Ok(())
}

/// The companions of the player who carry things, the player first.
pub fn companions(world: &World) -> Vec<i64> {
    let members = world.main_party().map_or(&[][..], |p| &p.members);
    let heroes = members.iter().map(|s| s.troop);
    let others = heroes.filter(|t| *t != PLAYER && world.troop(*t).is_ok_and(|t| t.is_hero()));
    std::iter::once(PLAYER).chain(others).collect()
}

/// Moves soldiers or prisoners between parties. Returns how many went.
pub fn send_soldiers(
    world: &mut World,
    [from, to]: [i64; 2],
    troop: i64,
    number: i64,
    captives: bool,
) -> Result<i64, String> {
    if troop == PLAYER {
        return Err("You stay where you are.".to_owned());
    }
    let room = world.room(to, captives);
    if room <= 0 {
        return Err("There is no room for more.".to_owned());
    }
    let stacks = |world: &mut World, party| {
        let party = world.party_mut(party).map_err(|e| e.0)?;
        Ok::<_, String>(if captives {
            std::mem::take(&mut party.prisoners)
        } else {
            std::mem::take(&mut party.members)
        })
    };
    let mut source = stacks(world, from)?;
    let found = source.iter().find(|s| s.troop == troop).cloned();
    let number = number.min(room);
    // The healthy go first.
    let moved = remove(&mut source, troop, number);
    let mut target = stacks(world, to)?;
    if let Some(old) = found.filter(|_| moved > 0) {
        add(&mut target, troop, moved);
        let left = old.count - moved;
        let wounded = (old.wounded - left).max(0);
        let learned = old.experience * moved / old.count.max(1);
        if let Some(stack) = target.iter_mut().find(|s| s.troop == troop) {
            stack.wounded += wounded;
            stack.experience += learned;
        }
        if let Some(stack) = source.iter_mut().find(|s| s.troop == troop) {
            stack.wounded = old.wounded - wounded;
            stack.experience = old.experience - learned;
        }
    }
    for (party, stacks) in [(from, source), (to, target)] {
        let party = world.party_mut(party).map_err(|e| e.0)?;
        if captives {
            party.prisoners = stacks;
        } else {
            party.members = stacks;
        }
    }
    Ok(moved)
}

/// Sends soldiers of the player home, or lets prisoners go.
pub fn dismiss(world: &mut World, troop: i64, number: i64, captives: bool) {
    // Companions have to be spoken to.
    let is_hero = world.troop(troop).is_ok_and(|t| t.is_hero());
    if is_hero {
        return;
    }
    if let Ok(party) = world.party_mut(MAIN_PARTY) {
        let stacks = if captives {
            &mut party.prisoners
        } else {
            &mut party.members
        };
        remove(stacks, troop, number);
    }
}

/// Moves a stack of the player's party up or down. The order decides who comes
/// into battle first.
pub fn reorder(world: &mut World, at: usize, up: bool) {
    let Ok(party) = world.party_mut(MAIN_PARTY) else {
        return;
    };
    let other = if up { at.wrapping_sub(1) } else { at + 1 };
    // The player stays the first.
    if at > 0 && other > 0 && at.max(other) < party.members.len() {
        party.members.swap(at, other);
    }
}

/// What a stack can become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Upgrade {
    pub path: usize,
    pub troop: i64,
    /// How many have learned enough.
    pub ready: i64,
    /// What it costs for each of them.
    pub cost: i64,
}

/// The experience that one soldier of a kind needs for an upgrade.
fn needed(machine: &mut Machine<World>, troop: i64) -> i64 {
    let level = machine.host.troop(troop).map_or(1, |t| t.level);
    let usual = upgrade_experience(level);
    let needed = ask(machine, "game_get_upgrade_xp", &[troop], usual);
    machine.host.rules.upgrade_cost(needed)
}

pub fn upgrades(machine: &mut Machine<World>, stack: &Stack) -> Vec<Upgrade> {
    let Ok(troop) = machine.host.troop(stack.troop) else {
        return Vec::new();
    };
    if troop.is_hero() {
        return Vec::new();
    }
    let paths = troop.upgrades;
    if paths.iter().all(|next| *next <= 0) {
        return Vec::new();
    }
    let ready = (stack.experience / needed(machine, stack.troop)).min(stack.count);
    let cost = ask(machine, "game_get_upgrade_cost", &[stack.troop], 10);
    (paths.into_iter().enumerate())
        .filter(|(_, next)| *next > 0)
        .map(|(path, troop)| Upgrade {
            path,
            troop,
            ready,
            cost,
        })
        .collect()
}

/// Upgrades as many as have learned enough and can be paid for. Returns how
/// many.
pub fn upgrade(machine: &mut Machine<World>, troop: i64, path: usize, number: i64) -> i64 {
    let members = machine.host.main_party().map(|p| &p.members);
    let stack = members.and_then(|m| m.iter().find(|s| s.troop == troop));
    let Some(stack) = stack.cloned() else {
        return 0;
    };
    let options = upgrades(machine, &stack);
    let Some(option) = options.into_iter().find(|o| o.path == path) else {
        return 0;
    };
    let each = needed(machine, troop);
    let world = &mut machine.host;
    let gold = world.troop(PLAYER).map_or(0, |t| t.gold);
    let affordable = gold / option.cost.max(1);
    let number = number.min(option.ready).min(affordable).max(0);
    if number == 0 {
        return 0;
    }
    if let Ok(player) = world.troop_mut(PLAYER) {
        player.gold -= number * option.cost;
    }
    if let Ok(party) = world.party_mut(MAIN_PARTY) {
        if let Some(stack) = party.members.iter_mut().find(|s| s.troop == troop) {
            stack.experience -= number * each;
        }
        remove(&mut party.members, troop, number);
        add(&mut party.members, option.troop, number);
    }
    number
}

/// What a buyer pays for a prisoner of a kind, if they want one.
pub fn ransom(machine: &mut Machine<World>, troop: i64) -> Option<i64> {
    let wanted = ask(machine, "game_check_prisoner_can_be_sold", &[troop], 1);
    (wanted != 0).then(|| ask(machine, "game_get_prisoner_price", &[troop], 50))
}

/// Sells prisoners of the player. Returns what they brought.
pub fn sell_prisoners(machine: &mut Machine<World>, troop: i64, number: i64) -> i64 {
    let Some(price) = ransom(machine, troop) else {
        return 0;
    };
    let world = &mut machine.host;
    let Ok(party) = world.party_mut(MAIN_PARTY) else {
        return 0;
    };
    let gold = remove(&mut party.prisoners, troop, number) * price;
    if let Ok(player) = world.troop_mut(PLAYER) {
        player.gold += gold;
    }
    world.signal("snd_money_received");
    gold
}

/// A sum of money as the module writes it.
pub fn money(machine: &mut Machine<World>, amount: i64) -> String {
    machine.state.result_text = None;
    battles::call(machine, "game_get_money_text", &[amount]);
    let text = machine.state.result_text.take();
    text.unwrap_or_else(|| amount.to_string())
}

/// What one soldier of a kind costs every week.
pub fn wage(machine: &mut Machine<World>, troop: i64) -> i64 {
    ask(machine, "game_get_troop_wage", &[troop, MAIN_PARTY], 0)
}

/// What the module has to say about an item besides its numbers.
pub fn remarks(machine: &mut Machine<World>, slot: Slot) -> Vec<String> {
    const LINES: i64 = 8;
    let mut out = Vec::new();
    for line in 0..LINES {
        machine.state.result_text = None;
        let parameters = [slot.item, line, slot.modifier];
        battles::call(machine, "game_get_item_extra_text", &parameters);
        out.extend(machine.state.result_text.take());
    }
    out.retain(|text| !text.trim().is_empty());
    out
}

/// A skill that helps the whole party.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartySkill {
    pub skill: usize,
    /// Who is the best at it.
    pub troop: i64,
    pub level: i64,
    /// What the leader adds to it.
    pub bonus: i64,
}

/// The skills that help the party of the player.
pub fn party_skills(world: &World) -> Vec<PartySkill> {
    const PARTY: i64 = 0x10;
    let Some(party) = world.main_party() else {
        return Vec::new();
    };
    let heroes: Vec<i64> = companions(world)
        .into_iter()
        .filter(|t| world.troop(*t).is_ok() && !world.is_wounded(*t))
        .collect();
    let skills = world.module.skills.iter().enumerate();
    let skills = skills.filter(|(_, s)| s.flags & PARTY != 0);
    skills
        .filter_map(|(skill, _)| {
            let level = |id: i64| world.skill_with_books(id, skill);
            // The first of those who are equally good.
            let troop = (heroes.iter().rev().copied()).max_by_key(|t| level(*t))?;
            let best = level(troop);
            (best > 0).then(|| PartySkill {
                skill,
                troop,
                level: best,
                bonus: world.party_skill(party, skill) - best,
            })
        })
        .collect()
}

/// What the party of the player costs every week, as the module counts it.
pub fn wages(machine: &mut Machine<World>) -> i64 {
    ask(machine, "game_get_total_wage", &[], 0)
}

/// How many are in a party, and how many can be.
pub fn size(world: &World, party: i64, captives: bool) -> (i64, Option<i64>) {
    let number = world.party(party).map_or(0, |p| {
        count(if captives { &p.prisoners } else { &p.members })
    });
    let limit = (party == MAIN_PARTY).then(|| world.realm.limits[usize::from(captives)]);
    (number, limit)
}

/// The lines of a page of the notes.
pub fn note(machine: &mut Machine<World>, kind: Kind, id: i64) -> Vec<String> {
    const LINES: i64 = 16;
    let script = match kind {
        Kind::Troop => "game_get_troop_note",
        Kind::Faction => "game_get_faction_note",
        Kind::Party => "game_get_center_note",
        _ => "game_get_quest_note",
    };
    let mut out = Vec::new();
    if kind == Kind::Quest
        && let Some(quest) = usize::try_from(id)
            .ok()
            .and_then(|i| machine.host.realm.quests.get(i))
    {
        out.push(quest.text.clone());
    }
    // The window of quests leaves out the notes where `module.ini` says so.
    let shows = machine.host.module.ini.flag("show_quest_notes");
    let lines = if kind == Kind::Quest && shows == Some(false) {
        0
    } else {
        LINES
    };
    for line in 0..lines {
        // With this answer the text is in the first string.
        let answers = battles::call(machine, script, &[id, line]) == Some(1);
        let own = answers.then(|| machine.state.strings[0].clone());
        // What scripts have written down is shown if the module has nothing to
        // say itself.
        let stored = machine.host.realm.notes.lines.get(&(kind, id, line));
        let text = own.or_else(|| stored.map(|(text, _)| text.clone()));
        out.extend(text.filter(|t| !t.trim().is_empty()));
    }
    out
}

/// Lines that a script writes one at a time, before it is asked no further.
const SCRIPT_LINES: i64 = 16;

/// The text of a page about the game: the lines that the module writes for it,
/// or else the text of its record. How the original puts the two together is
/// not known.
pub fn info_page(machine: &mut Machine<World>, id: i64) -> Vec<String> {
    let mut out = Vec::new();
    for line in 0..SCRIPT_LINES {
        // As with the other notes, the answer 1 says that the text is there.
        if battles::call(machine, "game_get_info_page_note", &[id, line]) != Some(1) {
            continue;
        }
        let text = machine.state.strings[0].clone();
        out.extend(Some(text).filter(|t| !t.trim().is_empty()));
    }
    if out.is_empty() {
        let page = usize::try_from(id).ok();
        let page = page.and_then(|i| machine.host.module.info_pages.get(i));
        out.extend(page.map(|p| decode(&p.text)));
    }
    out
}

/// The lines of the statistics of the player, which the module writes. The
/// script is asked for one line after the other until it writes none.
pub fn statistics(machine: &mut Machine<World>) -> Vec<String> {
    let name = "game_get_statistics_line";
    let mut out = Vec::new();
    let Some(script) = machine.program.script(name) else {
        return out;
    };
    for line in 0..SCRIPT_LINES {
        machine.state.result_text = None;
        machine.call(script, &[line]);
        match machine.state.result_text.take() {
            Some(text) => out.push(text),
            None => break,
        }
    }
    out
}

/// The buttons that a right click on a party of the map offers: their words and
/// the numbers that say what they do.
pub fn context_menu(machine: &mut Machine<World>, party: i64) -> Vec<(String, i64)> {
    machine.host.ui.offers.clear();
    battles::call(machine, "game_context_menu_get_buttons", &[party]);
    std::mem::take(&mut machine.host.ui.offers)
}

/// Does what a button of that menu says. Numbers below zero are orders of the
/// engine's own, which the modules name "Move here" and "Accompany". Which
/// number is which order is read from those names; the other numbers go back
/// to the module.
pub fn context_button(machine: &mut Machine<World>, party: i64, value: i64) {
    const MOVE_HERE: i64 = -7;
    const ACCOMPANY: i64 = -6;
    match value {
        MOVE_HERE => machine.host.order(Order::Party(party)),
        ACCOMPANY => machine.host.order(Order::Follow(party)),
        _ => {
            let parameters = [party, value];
            battles::call(
                machine,
                "game_event_context_menu_button_clicked",
                &parameters,
            );
        }
    }
}

/// Lets the module name the party of the player, once the player has a name.
pub fn name_player_party(machine: &mut Machine<World>) {
    battles::call(machine, "game_reset_player_party_name", &[]);
}

/// The name of a page of the notes.
pub fn page_name(world: &World, kind: Kind, id: i64) -> String {
    let name = match kind {
        Kind::Quest => {
            let quest = usize::try_from(id)
                .ok()
                .and_then(|i| world.realm.quests.get(i));
            quest.map(|q| q.title.clone())
        }
        Kind::Troop => world.troop(id).ok().map(|t| t.name.clone()),
        Kind::Party => world.party(id).ok().map(|p| p.name.clone()),
        Kind::Faction => {
            let names = &world.realm.faction_names;
            usize::try_from(id).ok().and_then(|i| names.get(i).cloned())
        }
        _ => None,
    };
    name.unwrap_or_default()
}

/// The pages of the notes that the player may read.
pub fn pages(world: &World, kind: Kind) -> Vec<i64> {
    if kind == Kind::Quest {
        let quests = (0..).zip(&world.realm.quests);
        return (quests.filter(|(_, q)| q.active).map(|(id, _)| id)).collect();
    }
    let shown = world.realm.notes.shown.iter();
    shown
        .filter(|(k, _)| *k == kind)
        .map(|(_, id)| *id)
        .collect()
}
