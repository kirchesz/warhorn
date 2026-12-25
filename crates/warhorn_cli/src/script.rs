//! Runs module scripts without a window and counts the operations they use.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use warhorn_data::module;
use warhorn_script::{Machine, Report, Status, blocks, name, status};
use warhorn_vfs::GameDir;
use warhorn_world::{World, campaign};

use crate::Outcome;

/// How often triggers are checked while time passes.
const HOURS_PER_STEP: f64 = 0.25;
const SHOWN: usize = 15;

pub struct Options<'a> {
    pub module: &'a str,
    pub script: &'a str,
    pub parameters: &'a [i64],
    pub seed: u64,
    /// Campaign time that passes after the script.
    pub hours: f64,
    pub messages: bool,
    pub all: bool,
}

pub fn run(game: &GameDir, options: &Options) -> Outcome {
    let module = Arc::new(module::load(game, options.module)?);
    let mut machine = campaign(Arc::clone(&module), options.seed);
    let program = Arc::clone(&machine.program);
    for script in program.unbalanced() {
        eprintln!("warning: a try block of {script} does not close");
    }
    let Some(script) = program.script(options.script) else {
        eprintln!("error: {} has no script {:?}", module.name, options.script);
        return Ok(false);
    };
    let start = Instant::now();
    let finished = machine.call(script, options.parameters);
    let end = if !machine.report.stopped.is_empty() {
        "was stopped"
    } else if finished {
        "ran to the end"
    } else {
        "ended at a condition that failed"
    };
    println!(
        "{}: {} {end}, {} operations in {:.2} s",
        module.name,
        options.script,
        machine.report.steps,
        start.elapsed().as_secs_f32()
    );
    if options.hours > 0.0 {
        let (before, start) = (machine.report.steps, Instant::now());
        for _ in 0..(options.hours / HOURS_PER_STEP).ceil() as u64 {
            machine.pass(HOURS_PER_STEP);
            if !machine.report.stopped.is_empty() {
                break;
            }
        }
        println!(
            "{} hours passed, {} operations in {:.2} s",
            machine.hours(),
            machine.report.steps - before,
            start.elapsed().as_secs_f32()
        );
    }
    describe(&machine, options.messages);
    println!("State hash {:016x}", machine.hash());
    print_report(&machine.report, options.all);
    Ok(finished)
}

pub fn describe(machine: &Machine<World>, messages: bool) {
    let (state, world) = (&machine.state, &machine.host);
    let parties = world.parties.iter().flatten();
    let people: i64 = (parties.clone())
        .flat_map(|p| &p.members)
        .map(|s| s.count)
        .sum();
    println!(
        "  {} parties with {people} members, {} slots, {} messages",
        parties.count(),
        state.slots.len(),
        world.realm.messages.len()
    );
    let registers: Vec<String> = (state.registers.iter().take(8).enumerate())
        .filter(|(_, value)| **value != 0)
        .map(|(i, value)| format!("reg{i} = {value}"))
        .collect();
    println!("  {}", registers.join(", "));
    if let Some(result) = state.result {
        println!("  trigger result {result}");
    }
    if messages {
        for message in &world.realm.messages {
            println!("  > {}", warhorn_world::links::plain(&message.text));
        }
    }
}

pub fn print_report(report: &Report, all: bool) {
    let shown = |count: usize| if all { count } else { count.min(SHOWN) };
    println!("\nUnknown operations: {}", report.unknown.len());
    let mut unknown: Vec<_> = report.unknown.iter().collect();
    unknown.sort_by_key(|(_, u)| std::cmp::Reverse(u.calls));
    for (opcode, unknown) in &unknown[..shown(unknown.len())] {
        let script = unknown.scripts.iter().max_by_key(|(_, calls)| **calls);
        let script = script.map_or("", |(name, _)| name.as_str());
        println!(
            "  {opcode:>5} {:<40} {:>8} calls, most in {script}",
            name(**opcode),
            unknown.calls
        );
    }
    for (script, times) in &report.stopped {
        println!("Stopped because it ran for too long: {script}, {times} times");
    }
    let calls: u64 = report.partial.values().sum();
    let names: Vec<String> = report.partial.keys().map(|&o| name(o)).collect();
    println!(
        "Partly implemented: {} ({calls} calls): {}",
        names.len(),
        names.join(", ")
    );
    println!("Script errors: {}", report.faults.len());
    let mut faults: Vec<_> = report.faults.iter().collect();
    faults.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    for ((opcode, script, fault), count) in &faults[..shown(faults.len())] {
        println!("  {count:>8} times {} in {script}: {fault}", name(*opcode));
    }
}

/// Uses of an operation in each module.
type Uses = BTreeMap<u32, Vec<u64>>;

pub fn coverage(game: &GameDir, wanted: &[String], all: bool) -> Outcome {
    let names = if wanted.is_empty() {
        game.modules()?
    } else {
        wanted.to_vec()
    };
    let mut modules = Vec::new();
    let mut uses = Uses::new();
    for (index, name) in names.iter().enumerate() {
        let module = module::load(game, name)?;
        for (opcode, count) in blocks(module.blocks().into_iter().map(|(_, block)| block)) {
            uses.entry(opcode).or_insert_with(|| vec![0; names.len()])[index] = count;
        }
        modules.push(module.name.clone());
    }
    println!("{} operations are used\n", uses.len());
    println!("{:<24}{:>18}{:>18}{:>18}", "", "done", "partial", "missing");
    for (index, module) in modules.iter().enumerate() {
        print_counts(module, &uses, |counts| counts[index]);
    }
    print_counts("Together", &uses, |counts| counts.iter().sum());
    println!("\nDistinct operations, and their share of all that is written.\n");

    let mut rows: Vec<(u32, &Vec<u64>)> = uses.iter().map(|(o, c)| (*o, c)).collect();
    if !all {
        rows.retain(|(opcode, _)| status::<World>(*opcode) == Status::Missing);
        rows.sort_by_key(|(_, counts)| std::cmp::Reverse(counts.iter().sum::<u64>()));
        println!("Missing operations used most; --all lists everything:");
        rows.truncate(SHOWN * 2);
    }
    for (opcode, counts) in rows {
        let counts: String = counts.iter().map(|c| format!("{c:>8}")).collect();
        let status = match status::<World>(opcode) {
            Status::Done => "done",
            Status::Partial => "partial",
            Status::Missing => "missing",
        };
        let name = name(opcode);
        println!("{opcode:>5} {name:<52}{counts}  {status}");
    }
    Ok(true)
}

fn print_counts(module: &str, uses: &Uses, count: impl Fn(&[u64]) -> u64) {
    let used = || uses.iter().map(|(o, c)| (*o, count(c))).filter(|u| u.1 > 0);
    let total: u64 = used().map(|(_, count)| count).sum();
    let cells: String = [Status::Done, Status::Partial, Status::Missing]
        .into_iter()
        .map(|wanted| {
            let here = || used().filter(|(o, _)| status::<World>(*o) == wanted);
            let share = here().map(|(_, count)| count).sum::<u64>() as f64 / total as f64;
            format!("{:>10} {:>5.1}%", here().count(), share * 100.0)
        })
        .collect::<Vec<_>>()
        .join(" ");
    println!("{module:<24}{cells}");
}
