//! Lets a campaign run without a window and says what happened in it.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use warhorn_data::module;
use warhorn_script::Machine;
use warhorn_vfs::GameDir;
use warhorn_world::screens::Next;
use warhorn_world::travel::{self, HOURS_PER_STEP, flag};
use warhorn_world::{World, campaign, distance};

use crate::{Outcome, script};

pub struct Options<'a> {
    pub module: &'a str,
    pub days: u32,
    pub seed: u64,
    pub messages: bool,
    pub all: bool,
}

/// What is counted while time passes.
#[derive(Default)]
struct Tally {
    battles: usize,
    longest_battle: u64,
    meetings: BTreeMap<String, usize>,
    screens: usize,
    walked: f64,
    stuck: usize,
}

/// The factions that hold towns, castles and villages.
fn owners(world: &World) -> Vec<(usize, i64)> {
    let parties = world.parties.iter().enumerate();
    parties
        .filter_map(|(id, p)| Some((id, p.as_ref()?)))
        .filter(|(_, p)| p.has(flag::STATIC))
        .map(|(id, p)| (id, p.faction))
        .collect()
}

pub fn run(game: &GameDir, options: &Options) -> Outcome {
    let module = Arc::new(module::load(game, options.module)?);
    let mut machine = campaign(module, options.seed);
    let Some(start) = machine.program.script("game_start") else {
        eprintln!("error: {} has no campaign", options.module);
        return Ok(false);
    };
    machine.call(start, &[]);
    let before = owners(&machine.host);
    let clock = Instant::now();
    let mut tally = Tally::default();
    let steps = (f64::from(options.days) * 24.0 / HOURS_PER_STEP) as u64;
    for _ in 0..steps {
        step(&mut machine, &mut tally);
        if !machine.report.stopped.is_empty() {
            break;
        }
    }
    println!(
        "{} days passed in {:.1} s, {} operations",
        f64::from(options.days),
        clock.elapsed().as_secs_f32(),
        machine.report.steps
    );
    let world = &machine.host;
    let taken = before.iter().zip(owners(world)).filter(|(a, b)| **a != *b);
    println!(
        "  parties walked {:.0} units, {} times a party could not go on",
        tally.walked, tally.stuck
    );
    println!(
        "  {} battles, the longest took {} hours; {} places changed hands",
        tally.battles,
        tally.longest_battle / 8,
        taken.count()
    );
    let meetings: usize = tally.meetings.values().sum();
    println!(
        "  the player met {meetings} parties and closed {} screens",
        tally.screens
    );
    for (name, times) in &tally.meetings {
        println!("    {times:>4} {name}");
    }
    script::describe(&machine, options.messages);
    println!("State hash {:016x}", machine.hash());
    script::print_report(&machine.report, options.all);
    Ok(machine.report.stopped.is_empty() && machine.report.faults.is_empty())
}

fn step(machine: &mut Machine<World>, tally: &mut Tally) {
    let places: Vec<_> = (machine.host.parties.iter())
        .map(|p| p.as_ref().map(|p| p.place()))
        .collect();
    let battles = machine.host.travel.battles.clone();
    let next = travel::step(machine);
    let world = &mut machine.host;
    for (party, place) in world.parties.iter().zip(places) {
        if let (Some(party), Some(place)) = (party, place)
            && !party.has(flag::STATIC)
        {
            let walked = distance(party.place(), place);
            // Scripts put parties elsewhere at once; that is not walking.
            if walked < 2.0 {
                tally.walked += f64::from(walked);
            }
            if walked == 0.0 && !party.course.way.is_empty() && party.course.opponent < 0 {
                tally.stuck += 1;
            }
        }
    }
    for battle in &world.travel.battles {
        let is_new = !battles
            .iter()
            .any(|b| (b.attacker, b.defender) == (battle.attacker, battle.defender));
        tally.battles += usize::from(is_new);
        let took = battle.next.saturating_sub(battle.start);
        tally.longest_battle = tally.longest_battle.max(took);
    }
    if let Some(encounter) = world.travel.encounter
        && let Ok(party) = world.party(encounter.party)
    {
        *tally.meetings.entry(party.name.clone()).or_default() += 1;
    }
    if next != Next::Stay || world.travel.encounter.is_some() {
        // Nobody is there to answer: whatever opens is closed.
        tally.screens += 1;
        travel::leave(world);
    }
}
