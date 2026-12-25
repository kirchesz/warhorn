//! Commands about the campaign: time, parties, troops, factions, quests and
//! saved games.

use bevy::prelude::*;
use warhorn_data::keys;
use warhorn_mission::fight::Fight;
use warhorn_script::{Due, Kind, Random};
use warhorn_ui::{Action, Screen, WindowUi};
use warhorn_world::cues::Fall;
use warhorn_world::travel::{STEPS_PER_HOUR, behavior};
use warhorn_world::{
    MAIN_PARTY, NOBODY, PLAYER, Party, Slot, Stack, World as Calradia, distance, links, listing,
    loadout, save, windows,
};

use super::script::operate;
use super::{Answer, Command, change, cut, in_scene, look, machine, machine_mut, need, number};
use crate::play::Play;

pub const COMMANDS: &[Command] = &[
    look(
        "campaign",
        "",
        "time, place, weather and what goes on",
        campaign,
    ),
    look(
        "parties",
        "[name]",
        "the parties, the nearest first",
        parties,
    ),
    look(
        "party",
        "[id]",
        "who is in a party and what it wants",
        party,
    ),
    look(
        "troop",
        "[id]",
        "skills, weapons and goods of someone",
        troop,
    ),
    look(
        "kit",
        "<troop> [draws]",
        "what soldiers of a kind take into battle, counted over many draws",
        kit,
    ),
    look(
        "triggers",
        "[campaign]",
        "when the triggers of the mission or of the campaign run",
        triggers,
    ),
    look(
        "factions",
        "[id]",
        "factions and what they think of each other",
        factions,
    ),
    look("quests", "", "quests that are open", quests),
    look("messages", "[count]", "the last messages", messages),
    look(
        "statistics",
        "",
        "what the module says the player has done",
        statistics,
    ),
    look(
        "ini",
        "[part]",
        "the keys of module.ini, and whether Warhorn reads them",
        ini,
    ),
    change(
        "context",
        "<party> [button]",
        "the menu of a party on the map, and presses a button of it",
        context,
    ),
    look(
        "saves",
        "[check]",
        "saved games; check saves into the memory and compares",
        saves,
    ),
    change(
        "gold",
        "<denars>",
        "gives the player money, or takes it",
        gold,
    ),
    change("xp", "<points> [troop]", "gives experience", experience),
    change(
        "give",
        "<item> [count] [modifier]",
        "puts items into the bags of the player",
        give,
    ),
    change(
        "join",
        "<troop> [count]",
        "adds soldiers to the party of the player",
        join,
    ),
    look(
        "zoom",
        "<distance> [degrees]",
        "how far the camera of the map is, and how it is turned",
        zoom,
    ),
    look(
        "rush",
        "[times]",
        "how fast time passes on the map, or how much faster with Control and Space",
        rush,
    ),
    change("goto", "<party>", "puts the player next to a party", go),
    change("hours", "<count>", "lets hours pass on the map", hours),
];

/// Steps of the campaign that one command may run.
const MOST_HOURS: u64 = 24 * 30;

/// Finds a party by its number, its id in the module or its name.
fn find(world: &Calradia, text: &str) -> Result<i64, String> {
    let id = match text.parse::<i64>() {
        Ok(number) => Some(number),
        Err(_) => listing::locate(&world.module, listing::PARTY, text).map(|p| p as i64),
    };
    let id = id.or_else(|| {
        let wanted = text.to_lowercase();
        let named = |p: &Party| p.name.to_lowercase() == wanted;
        let all = (0..).zip(&world.parties);
        let mut found = all.filter_map(|(id, p)| Some((id, p.as_ref().filter(|p| named(p))?)));
        found.next().map(|(id, _)| id)
    });
    let id = id.ok_or_else(|| format!("there is no party {text:?}"))?;
    world.party(id).map_err(|f| f.0)?;
    Ok(id)
}

fn party_name(world: &Calradia, id: i64) -> String {
    match world.party(id) {
        Ok(party) => format!("{} ({id})", party.name),
        Err(_) if id == NOBODY => "nobody".to_owned(),
        Err(_) => format!("party {id}, which is gone"),
    }
}

fn faction_name(world: &Calradia, id: i64) -> String {
    let names = &world.realm.faction_names;
    let name = usize::try_from(id).ok().and_then(|i| names.get(i));
    name.map_or_else(|| id.to_string(), Clone::clone)
}

fn wants(world: &Calradia, party: &Party) -> String {
    let what = match party.ai.behavior {
        behavior::HOLD => "stays",
        behavior::TRAVEL_TO_PARTY => "travels to",
        behavior::PATROL_LOCATION => "patrols around a place",
        behavior::PATROL_PARTY => "patrols around",
        behavior::ATTACK_PARTY => "attacks",
        behavior::AVOID_PARTY => "avoids",
        behavior::TRAVEL_TO_POINT => "travels to a place",
        behavior::TRAVEL_TO_SHIP => "travels to a ship",
        behavior::ESCORT_PARTY => "escorts",
        behavior::DRIVEN_BY_PARTY => "is driven by",
        _ => "does something unknown to",
    };
    let [x, y, _] = party.ai.target.origin;
    match party.ai.behavior {
        behavior::HOLD => what.to_owned(),
        behavior::PATROL_LOCATION | behavior::TRAVEL_TO_POINT => format!("{what}, {x:.1} {y:.1}"),
        _ => format!("{what} {}", party_name(world, party.ai.object)),
    }
}

fn stacks(world: &Calradia, stacks: &[Stack], out: &mut Vec<String>) {
    for stack in stacks {
        let id = listing::called(&world.module, listing::TROOP, stack.troop);
        let hurt = match stack.wounded {
            0 => String::new(),
            wounded => format!(", {wounded} wounded"),
        };
        out.push(format!("  {:>4} {id}{hurt}", stack.count));
    }
}

fn campaign(app: &mut World, _: &[&str]) -> Answer {
    let machine = machine(app)?;
    let world = &machine.host;
    let hours = machine.hours();
    let mut out = vec![format!(
        "day {}, {}:00, {hours:.1} hours since the start; {} steps of travel",
        hours as i64 / 24 + 1,
        world.realm.time_of_day(),
        world.travel.steps
    )];
    if let Ok(main) = world.party(MAIN_PARTY) {
        let [x, y] = main.place();
        let ground = world.map.at(x, y);
        let ground = ground.map_or_else(
            || "off the map".to_owned(),
            |(terrain, height)| format!("terrain {terrain}, height {height:.2}"),
        );
        out.push(format!("the player is at {x:.2} {y:.2}, {ground}"));
        out.push(format!("  and {}", wants(world, main)));
    }
    let weather = world.weather();
    let falls = match weather.falls {
        None => "dry".to_owned(),
        Some((Fall::Rain, amount)) => format!("rain {amount}"),
        Some((Fall::Snow, amount)) => format!("snow {amount}"),
    };
    let (clouds, haze) = (weather.clouds, weather.haze);
    out.push(format!("weather: clouds {clouds}, haze {haze}, {falls}"));
    let there = world.parties.iter().flatten().count();
    out.push(format!(
        "{there} parties ({} numbers), {} are seen, {} fights without the player",
        world.parties.len(),
        world.travel.seen.len(),
        world.travel.battles.len()
    ));
    for battle in &world.travel.battles {
        let sides = [battle.attacker, battle.defender].map(|p| party_name(world, p));
        out.push(format!("  {} against {}", sides[0], sides[1]));
    }
    if let Some(met) = &world.travel.encounter {
        out.push(format!(
            "the player has met {}",
            party_name(world, met.party)
        ));
    }
    if let Some(rest) = &world.travel.rest {
        out.push(format!("the player rests: {rest:?}"));
    }
    if world.realm.mission.requested {
        let scene = world.realm.mission.scene.unwrap_or(NOBODY);
        let scene = listing::called(&world.module, listing::SCENE, scene);
        out.push(format!("a mission in {scene} is asked for"));
    }
    out.push(format!("{} slots are set", machine.state.slots.len()));
    Ok(out.join("\n"))
}

fn parties(app: &mut World, words: &[&str]) -> Answer {
    let world = &machine(app)?.host;
    let here = world.party(MAIN_PARTY).map_or([0.0; 2], Party::place);
    let wanted = words.join(" ").to_lowercase();
    let all = (0..).zip(&world.parties);
    let mut found: Vec<(f32, String)> = all
        .filter_map(|(id, party)| Some((id, party.as_ref()?)))
        .filter(|(id, party)| {
            let of_module = listing::called(&world.module, listing::PARTY, *id);
            party.name.to_lowercase().contains(&wanted) || of_module.contains(&wanted)
        })
        .map(|(id, party)| {
            let far = distance(here, party.place());
            let count = party.size();
            let seen = if world.is_seen(id) { ' ' } else { '-' };
            let does = wants(world, party);
            let name = &party.name;
            (
                far,
                format!("{id:>5}{seen} {far:>7.1} {count:>4}  {name}: {does}"),
            )
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    if found.is_empty() {
        return Err(format!("no party is called {wanted:?}"));
    }
    let mut out = vec!["number  distance  men  (- is not seen)".to_owned()];
    out.extend(found.into_iter().map(|(_, line)| line));
    Ok(cut(out, 40))
}

fn party(app: &mut World, words: &[&str]) -> Answer {
    let machine = machine(app)?;
    let world = &machine.host;
    let id = match words {
        [] => MAIN_PARTY,
        _ => find(world, &words.join(" "))?,
    };
    let party = world.party(id).map_err(|f| f.0)?;
    let [x, y] = party.place();
    let template = listing::called(&world.module, listing::TEMPLATE, party.template);
    let mut out = vec![
        format!(
            "{} ({id}, {}), template {template}, flags {:#x}",
            party.name,
            listing::called(&world.module, listing::PARTY, id),
            party.flags
        ),
        format!(
            "at {x:.2} {y:.2}, of {}, {}",
            faction_name(world, party.faction),
            wants(world, party)
        ),
        format!(
            "speed {:.2}, sight {:.1}, morale {}, gold {}, {} corners of its way are left",
            party.course.speed,
            party.course.sight,
            party.morale,
            party.gold,
            party.course.way.len()
        ),
        format!(
            "aggressiveness {}, courage {}, initiative {}",
            party.ai.aggressiveness, party.ai.courage, party.ai.initiative
        ),
    ];
    let parts = world.speed_parts(party);
    out.push(format!(
        "speed now {:.2} by day in the open, without the script of the module: \
         pace {:.2}, path-finding {}, morale {}, \
         size {} ({} members, {} prisoners, {} spare horses), {:.0} kg of goods, load {:.2}",
        parts.units(),
        parts.pace,
        parts.pathfinding,
        parts.morale,
        parts.size(),
        parts.members,
        parts.prisoners,
        parts.spare_horses,
        parts.goods,
        parts.load()
    ));
    if id == MAIN_PARTY {
        for &[troop, skill, levels] in &world.book_skills {
            let skill = usize::try_from(skill).ok();
            let skill = skill.and_then(|s| world.module.skills.get(s));
            out.push(format!(
                "a book adds {levels} to {} of {}",
                skill.map_or("a skill", |s| &s.id),
                listing::called(&world.module, listing::TROOP, troop)
            ));
        }
    }
    let [now, about] = party.course.now;
    if now != party.ai.behavior || (now != behavior::HOLD && about != party.ai.object) {
        let name = party_name(world, about);
        out.push(format!("for the moment, behavior {now} about {name}"));
    }
    if party.course.town != NOBODY {
        out.push(format!("is in {}", party_name(world, party.course.town)));
    }
    if party.attached_to != NOBODY {
        out.push(format!(
            "goes with {}",
            party_name(world, party.attached_to)
        ));
    }
    let slots = machine.state.slots.of(Kind::Party, id).count();
    out.push(format!("{slots} slots, see `slot party {id}`"));
    out.push("members:".to_owned());
    stacks(world, &party.members, &mut out);
    if !party.prisoners.is_empty() {
        out.push("prisoners:".to_owned());
        stacks(world, &party.prisoners, &mut out);
    }
    Ok(cut(out, 120))
}

fn item(world: &Calradia, slot: &Slot) -> String {
    let id = listing::called(&world.module, listing::ITEM, slot.item);
    let modifiers = &world.module.item_modifiers;
    let modifier = usize::try_from(slot.modifier).ok();
    let modifier = modifier.filter(|m| *m > 0).and_then(|m| modifiers.get(m));
    let modifier = modifier.map_or_else(String::new, |m| format!(" ({})", m.id));
    let amount = match slot.amount {
        0 => String::new(),
        amount => format!(" {amount}"),
    };
    format!("{id}{modifier}{amount}")
}

fn troop(app: &mut World, words: &[&str]) -> Answer {
    let world = &machine(app)?.host;
    let module = &world.module;
    let id = match words.first() {
        None => PLAYER,
        Some(word) => {
            let found = listing::locate(module, listing::TROOP, word);
            found.ok_or_else(|| format!("there is no troop {word:?}"))? as i64
        }
    };
    let troop = world.troop(id).map_err(|f| f.0)?;
    let [strength, agility, intelligence, charisma] = troop.attributes;
    let [_, full] = troop.hit_points();
    let mut out = vec![
        format!(
            "{} ({id}, {}), of {}, flags {:#x}",
            troop.name,
            listing::called(module, listing::TROOP, id),
            faction_name(world, troop.faction),
            troop.flags
        ),
        format!(
            "level {}, {} experience, health {}% of {full}, {} denars",
            troop.level, troop.experience, troop.health, troop.gold
        ),
        format!("STR {strength}, AGI {agility}, INT {intelligence}, CHA {charisma}"),
    ];
    let skills = module.skills.iter().zip(troop.skills);
    let skills: Vec<String> = skills
        .filter(|(_, level)| *level > 0)
        .map(|(skill, level)| format!("{} {level}", skill.id.trim_start_matches("skl_")))
        .collect();
    out.push(format!("skills: {}", skills.join(", ")));
    // What the campaign has added to the record, at its start and since.
    if let Some(record) = usize::try_from(id).ok().and_then(|i| module.troops.get(i)) {
        let [s, a, i, c, _] = record.attributes;
        let attributes = troop.attributes.iter().sum::<i64>() - (s + a + i + c);
        let of_record: i64 = (record.skills.iter())
            .map(|word| (0..8).map(|k| (word >> (k * 4)) & 0xf).sum::<i64>())
            .sum();
        let skills = troop.skills.iter().sum::<i64>() - of_record;
        out.push(format!(
            "beyond troops.txt: {attributes} attribute points and {skills} skill points"
        ));
    }
    let names = [
        "one-handed",
        "two-handed",
        "polearm",
        "archery",
        "crossbow",
        "throwing",
        "firearm",
    ];
    let skilled = names.iter().zip(troop.proficiencies);
    let skilled: Vec<String> = skilled
        .map(|(name, value)| format!("{name} {value}"))
        .collect();
    out.push(format!("weapons: {}", skilled.join(", ")));
    let list = |slots: &[Option<Slot>]| {
        let items: Vec<String> = slots.iter().flatten().map(|s| item(world, s)).collect();
        items.join(", ")
    };
    out.push(format!("wears: {}", list(&troop.equipment)));
    out.push(format!("has: {}", list(&troop.bag)));
    let upgrades = troop.upgrades.iter().filter(|u| **u > 0);
    let upgrades: Vec<String> = upgrades
        .map(|u| listing::called(module, listing::TROOP, *u))
        .collect();
    if !upgrades.is_empty() {
        out.push(format!("becomes {}", upgrades.join(" or ")));
    }
    Ok(out.join("\n"))
}

fn triggers(app: &mut World, words: &[&str]) -> Answer {
    let campaign = match words {
        [] => false,
        ["campaign"] => true,
        _ => return Err("`triggers` or `triggers campaign`".to_owned()),
    };
    let mission = (app.get_resource::<Fight>()).filter(|_| !campaign);
    let (schedule, unit) = match mission {
        Some(fight) => (fight.mission.triggers(), "s"),
        None => (machine(app)?.triggers(), "h"),
    };
    let mut due: Vec<(usize, Due)> = schedule.due().enumerate().collect();
    // Those that are next come first, events last.
    let next = |d: &Due| (d.interval < 0.0, d.run.unwrap_or(d.check));
    due.sort_by(|(_, a), (_, b)| {
        let (a, b) = (next(a), next(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    let wait = |time: f64| match time {
        f64::INFINITY => "never".to_owned(),
        time => format!("in {time:.1} {unit}"),
    };
    let lines = due.iter().map(|(at, d)| {
        let what = match (d.interval < 0.0, d.run) {
            (true, _) => format!("event {}, heard {}", d.interval, wait(d.check)),
            (false, Some(run)) => format!("every {} {unit}, runs {}", d.interval, wait(run)),
            (false, None) => format!("every {} {unit}, asks {}", d.interval, wait(d.check)),
        };
        format!("{at:>4}  {what} (delay {}, rearm {})", d.delay, d.rearm)
    });
    Ok(cut(lines.collect(), 60))
}

/// Draws that `kit` counts if no number is given, and at most.
const DRAWS: u64 = 1000;
const MOST_DRAWS: u64 = 100_000;

fn kit(app: &mut World, words: &[&str]) -> Answer {
    let world = &machine(app)?.host;
    let module = &world.module;
    let word = words.first().ok_or("whose kit? `kit <troop> [draws]`")?;
    let found = listing::locate(module, listing::TROOP, word);
    let id = found.ok_or_else(|| format!("there is no troop {word:?}"))?;
    let record = module.troops.get(id).ok_or("it has no record")?;
    let draws = match words.get(1) {
        Some(word) => number::<u64>(word)?.clamp(1, MOST_DRAWS),
        None => DRAWS,
    };
    let person = (world.troop(id as i64)).map_err(|e| format!("{e:?}"))?;
    // Battles draw from what the troop owns now, and so does this. Merchants
    // are dressed out of their record.
    let has: Vec<i64> = if person.is_merchant() {
        record.inventory.iter().map(|&[item, _]| item).collect()
    } else {
        person.owned().collect()
    };
    let owned: Vec<(usize, _)> = (has.iter())
        .filter_map(|&item| {
            let at = usize::try_from(item).ok()?;
            Some((at, module.items.get(at)?))
        })
        .collect();
    let items: Vec<_> = owned.iter().map(|(_, item)| *item).collect();
    let mut worn = vec![0u64; items.len()];
    let mut arms = [0u64; loadout::ARMS + 1];
    for seed in 0..draws {
        let taken = loadout::draw(&items, person.flags, &mut Random::new(seed));
        let places = [taken.head, taken.body, taken.legs, taken.hands, taken.horse];
        for at in places.into_iter().flatten() {
            worn[at] += 1;
        }
        for &at in &taken.arms {
            worn[at] += 1;
        }
        arms[taken.arms.len().min(loadout::ARMS)] += 1;
    }
    let share = |count: u64| 100.0 * count as f64 / draws as f64;
    let mut out = vec![format!(
        "{} ({id}), flags {:#x}, {draws} draws",
        person.name, person.flags
    )];
    if world.player_dresses(id as i64) {
        out.push("the player dresses them: in a mission they wear their equipment".to_owned());
    }
    let weapons = arms.iter().enumerate().filter(|(_, count)| **count > 0);
    let weapons: Vec<String> = weapons
        .map(|(places, count)| format!("{places} in {:.0}%", share(*count)))
        .collect();
    out.push(format!("weapon places filled: {}", weapons.join(", ")));
    for ((item, record), count) in owned.iter().zip(worn) {
        out.push(format!(
            "{:>5.1}%  {} (value {})",
            share(count),
            listing::called(module, listing::ITEM, *item as i64),
            record.value
        ));
    }
    Ok(cut(out, 80))
}

fn factions(app: &mut World, words: &[&str]) -> Answer {
    let world = &machine(app)?.host;
    let module = &world.module;
    let id = |index: usize| listing::called(module, listing::FACTION, index as i64);
    let Some(word) = words.first() else {
        let mut men = vec![[0i64; 2]; module.factions.len()];
        for party in world.parties.iter().flatten() {
            let faction = usize::try_from(party.faction).ok();
            if let Some(sum) = faction.and_then(|f| men.get_mut(f)) {
                sum[0] += 1;
                sum[1] += party.size();
            }
        }
        let lines = men.iter().enumerate().filter(|(_, sum)| sum[0] > 0);
        let lines = lines.map(|(index, [parties, men])| {
            let name = faction_name(world, index as i64);
            format!(
                "{index:>4} {parties:>5} parties {men:>7} men  {name} ({})",
                id(index)
            )
        });
        return Ok(cut(lines.collect(), 60));
    };
    let index = listing::locate(module, listing::FACTION, word);
    let index = index.ok_or_else(|| format!("there is no faction {word:?}"))?;
    let relations = world.realm.relations.get(index);
    let relations = relations.ok_or("it has no relations")?;
    let mut others: Vec<(i64, usize)> = (relations.iter().enumerate())
        .filter(|(other, value)| *other != index && **value != 0)
        .map(|(other, value)| (*value, other))
        .collect();
    others.sort();
    let mut out = vec![format!(
        "{} ({})",
        faction_name(world, index as i64),
        id(index)
    )];
    out.extend(others.into_iter().map(|(value, other)| {
        let name = faction_name(world, other as i64);
        format!("{value:>5} {name} ({})", id(other))
    }));
    Ok(cut(out, 80))
}

fn quests(app: &mut World, _: &[&str]) -> Answer {
    let world = &machine(app)?.host;
    let all = world.module.quests.iter().zip(&world.realm.quests);
    let lines = all
        .filter(|(_, quest)| quest.active)
        .map(|(record, quest)| {
            let states = [
                (quest.succeeded, " succeeded"),
                (quest.failed, " failed"),
                (quest.concluded, " concluded"),
            ];
            let states = states.iter().filter(|s| s.0).map(|s| s.1);
            let states: String = states.collect();
            let giver = listing::called(&world.module, listing::TROOP, quest.giver);
            let title = links::plain(&quest.title);
            format!("{} from {giver}{states}: {title}", record.id)
        });
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() {
        return Ok("no quest is open".to_owned());
    }
    Ok(lines.join("\n"))
}

fn statistics(app: &mut World, _: &[&str]) -> Answer {
    let machine = machine_mut(app)?;
    let [killed, wounded, own_killed, own_wounded] = machine.host.tally;
    let mut out = vec![format!(
        "brought down: {killed} killed, {wounded} wounded; own side: {own_killed} killed, \
         {own_wounded} wounded"
    )];
    out.extend(windows::statistics(machine));
    Ok(out.join("\n"))
}

fn ini(app: &mut World, words: &[&str]) -> Answer {
    let module = &machine(app)?.host.module;
    let wanted = words.join(" ").to_lowercase();
    let lines: Vec<String> = (module.ini.entries.iter())
        // The files to load are many and say nothing.
        .filter(|(key, _)| !key.starts_with("load_"))
        .filter(|(key, _)| key.contains(&wanted))
        .map(|(key, value)| format!("{key} = {value}: {}", keys::status(key)))
        .collect();
    if lines.is_empty() {
        return Err(format!("module.ini has no key with {wanted:?}"));
    }
    Ok(cut(lines, 80))
}

fn context(app: &mut World, words: &[&str]) -> Answer {
    if in_scene(app) {
        return Err("only on the map".to_owned());
    }
    let (party, button) = match words {
        [party] => (party, None),
        [party, button] => (party, Some(number::<usize>(button)?)),
        _ => return Err("which party?".to_owned()),
    };
    let party = find(&machine(app)?.host, party)?;
    let ui = app.get_resource_mut::<WindowUi>();
    let ui = ui.ok_or("there are no screens")?.into_inner();
    let session = &mut ui.session;
    if !matches!(session.screen, Screen::Map(_)) {
        return Err("the map is not open".to_owned());
    }
    session.open_popup(party, [0.5, 0.4]);
    let Some(popup) = &session.popup else {
        return Ok("the module offers nothing for it".to_owned());
    };
    let lines = (popup.lines.iter().enumerate())
        .map(|(at, (text, value))| format!("{at}: {text} ({value})"))
        .collect::<Vec<_>>();
    if let Some(button) = button {
        session.act(Action::Context(button));
        return Ok(format!("pressed {button}"));
    }
    session.act(Action::Dismiss);
    Ok(lines.join("\n"))
}

fn messages(app: &mut World, words: &[&str]) -> Answer {
    let count: usize = words.first().map_or(Ok(20), |w| number(w))?;
    let all = &machine(app)?.host.realm.messages;
    let last = all.iter().skip(all.len().saturating_sub(count));
    let lines: Vec<String> = last.map(|m| links::plain(&m.text)).collect();
    Ok(lines.join("\n"))
}

fn saves(app: &mut World, words: &[&str]) -> Answer {
    if words == ["check"] {
        if in_scene(app) {
            return Err("games are saved on the map, not in a scene".to_owned());
        }
        let machine = machine(app)?;
        let bytes = save::save(machine, "check");
        let read = save::load(&machine.host.module, &bytes)?;
        let (before, after) = (machine.hash(), read.hash());
        if before != after {
            return Err(format!("{before:016x} has become {after:016x}"));
        }
        let size = bytes.len() as f64 / 1024.0;
        return Ok(format!(
            "{size:.0} KB, and it is read as it was: {before:016x}"
        ));
    }
    let lines = need::<Play>(app, "only `play` has saved games")?.saved();
    if lines.is_empty() {
        return Ok("no game is saved".to_owned());
    }
    Ok(lines.join("\n"))
}

fn gold(app: &mut World, words: &[&str]) -> Answer {
    let amount: i64 = number(words.first().ok_or("how much?")?)?;
    let machine = machine_mut(app)?;
    let word = amount.unsigned_abs().to_string();
    let operation = if amount < 0 {
        "troop_remove_gold"
    } else {
        "troop_add_gold"
    };
    operate(machine, &[operation, "0", &word])?;
    let gold = machine.host.troop(PLAYER).map_err(|f| f.0)?.gold;
    Ok(format!("the player has {gold} denars"))
}

fn experience(app: &mut World, words: &[&str]) -> Answer {
    let points = words.first().ok_or("how much?")?;
    let who = words.get(1).copied().unwrap_or("0");
    let machine = machine_mut(app)?;
    let found = listing::locate(&machine.host.module, listing::TROOP, who);
    let found = found.ok_or_else(|| format!("there is no troop {who:?}"))?;
    let number = found.to_string();
    operate(machine, &["add_xp_to_troop", points, &number])?;
    let troop = machine.host.troop(found as i64).map_err(|f| f.0)?;
    let (level, sum) = (troop.level, troop.experience);
    Ok(format!("{}: level {level}, {sum} experience", troop.name))
}

fn give(app: &mut World, words: &[&str]) -> Answer {
    let word = words.first().ok_or("which item?")?;
    let count: usize = words.get(1).map_or(Ok(1), |w| number(w))?;
    // The state of the piece, a line of item_modifiers.txt counted from 0.
    let modifier: i64 = words.get(2).map_or(Ok(0), |w| number(w))?;
    let modifier = modifier.to_string();
    let machine = machine_mut(app)?;
    let item = listing::locate(&machine.host.module, listing::ITEM, word);
    let item = item
        .ok_or_else(|| format!("there is no item {word:?}"))?
        .to_string();
    let mut said = String::new();
    for _ in 0..count.min(100) {
        said = operate(machine, &["troop_add_item", "0", &item, &modifier])?;
    }
    Ok(said)
}

fn join(app: &mut World, words: &[&str]) -> Answer {
    let word = words.first().ok_or("who?")?;
    let count = words.get(1).copied().unwrap_or("1");
    let machine = machine_mut(app)?;
    let troop = listing::locate(&machine.host.module, listing::TROOP, word);
    let troop = troop
        .ok_or_else(|| format!("there is no troop {word:?}"))?
        .to_string();
    operate(machine, &["party_add_members", "0", &troop, count])
}

const NOT_ON_MAP: &str = "only on the campaign map";

fn on_map(app: &World) -> Result<(), String> {
    let ui = app.get_resource::<WindowUi>();
    let is = ui.is_some_and(|ui| matches!(ui.session.screen, Screen::Map(_)));
    (is && !in_scene(app))
        .then_some(())
        .ok_or(NOT_ON_MAP.to_owned())
}

fn go(app: &mut World, words: &[&str]) -> Answer {
    on_map(app)?;
    let world = &mut machine_mut(app)?.host;
    let id = find(world, &words.join(" "))?;
    world.put_near(MAIN_PARTY, id, 1.0)?;
    Ok(format!("next to {}", party_name(world, id)))
}

fn zoom(app: &mut World, words: &[&str]) -> Answer {
    on_map(app)?;
    let distance = number(words.first().ok_or("how far?")?)?;
    let degrees = words.get(1).map(|w| number(w)).transpose()?;
    let distance = crate::map::zoom(app, distance, degrees).ok_or(NOT_ON_MAP)?;
    Ok(format!("the camera is {distance:.1} away"))
}

fn rush(app: &mut World, words: &[&str]) -> Answer {
    on_map(app)?;
    let times: Option<f64> = words.first().map(|w| number(w)).transpose()?;
    if times.is_some_and(|t| !(1.0..=100.0).contains(&t)) {
        return Err("from 1 to 100 times".to_owned());
    }
    let [now, rush] = crate::map::rush(app, times).ok_or(NOT_ON_MAP)?;
    let now = match now {
        0.0 => "time stands still".to_owned(),
        1.0 => "time passes as usual".to_owned(),
        now => format!("time passes {now} times as fast as usual"),
    };
    Ok(format!("{now}, {rush} times with Control and Space"))
}

fn hours(app: &mut World, words: &[&str]) -> Answer {
    on_map(app)?;
    let count: u64 = number(words.first().ok_or("how many?")?)?;
    let begun = std::time::Instant::now();
    let mut ui = app.get_resource_mut::<WindowUi>().ok_or(NOT_ON_MAP)?;
    let mut steps = 0;
    for _ in 0..count.min(MOST_HOURS) * STEPS_PER_HOUR {
        // A script may have opened something.
        if !matches!(ui.session.screen, Screen::Map(_)) || !ui.session.questions.is_empty() {
            break;
        }
        ui.session.travel();
        steps += 1;
    }
    let (passed, took) = (steps as f64 / STEPS_PER_HOUR as f64, begun.elapsed());
    let stopped = if steps < count * STEPS_PER_HOUR {
        "; something has stopped it, see `screen`"
    } else {
        ""
    };
    let took = took.as_secs_f64();
    Ok(format!("{passed:.1} hours in {took:.2} s{stopped}"))
}
