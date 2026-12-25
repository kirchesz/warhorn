//! Commands about the machine that runs the scripts of the module.

use bevy::prelude::*;
use warhorn_data::Module;
use warhorn_script::{Code, Kind, Machine, Probe, name};
use warhorn_world::{World as Calradia, listing};

use super::{Answer, Command, change, cut, look, machine, machine_mut, number};

pub const COMMANDS: &[Command] = &[
    look(
        "report",
        "[unknown|partial|faults|reset]",
        "what went wrong in the scripts",
        report,
    ),
    look(
        "profile",
        "[on|off|steps]",
        "which scripts take the time",
        profile,
    ),
    look(
        "watch",
        "[script]",
        "writes down the calls of a script",
        watch,
    ),
    look(
        "calls",
        "",
        "the calls of the scripts that are watched",
        calls,
    ),
    change("call", "<script> [arguments]", "runs a script", call),
    change(
        "op",
        "<operation> [arguments]",
        "runs one operation",
        operation,
    ),
    change("global", "<name> [value]", "global variables", global),
    change("reg", "[number] [value]", "registers", register),
    look("str", "[number]", "string registers", strings),
    look("pos", "[number]", "position registers", positions),
    change(
        "slot",
        "<kind> <id> [slot] [value]",
        "slots of a record",
        slot,
    ),
    look(
        "hash",
        "",
        "a number for the whole state of the campaign",
        hash,
    ),
];

const MOST: usize = 40;

fn report(app: &mut World, words: &[&str]) -> Answer {
    if words == ["reset"] {
        machine_mut(app)?.report = Default::default();
        return Ok("counts from now on".to_owned());
    }
    let report = &machine(app)?.report;
    match words.first() {
        Some(&"unknown") => {
            let mut all: Vec<_> = report.unknown.iter().collect();
            all.sort_by_key(|(_, u)| std::cmp::Reverse(u.calls));
            let lines = all.into_iter().map(|(opcode, unknown)| {
                let scripts: Vec<&str> = unknown.scripts.keys().map(String::as_str).collect();
                let scripts = scripts[..scripts.len().min(4)].join(", ");
                format!("{:>8} {} in {scripts}", unknown.calls, name(*opcode))
            });
            Ok(cut(lines.collect(), MOST))
        }
        Some(&"partial") => {
            let mut all: Vec<_> = report.partial.iter().collect();
            all.sort_by_key(|(_, calls)| std::cmp::Reverse(**calls));
            let lines = all.into_iter();
            let lines = lines.map(|(opcode, calls)| format!("{calls:>8} {}", name(*opcode)));
            Ok(cut(lines.collect(), MOST))
        }
        Some(&"faults") => {
            let mut all: Vec<_> = report.faults.iter().collect();
            all.sort_by_key(|(_, calls)| std::cmp::Reverse(**calls));
            let lines = all.into_iter().map(|((opcode, script, fault), calls)| {
                format!("{calls:>8} {script}: {}: {fault}", name(*opcode))
            });
            Ok(cut(lines.collect(), MOST))
        }
        Some(other) => Err(format!("what is {other:?}?")),
        None => {
            let faults: u64 = report.faults.values().sum();
            let calls: u64 = report.unknown.values().map(|u| u.calls).sum();
            let partial: u64 = report.partial.values().sum();
            let mut out = vec![
                format!("{:>10} operations were run", report.steps),
                format!("{calls:>10} calls of {} unknown ones", report.unknown.len()),
                format!(
                    "{partial:>10} calls of {} that leave something out",
                    report.partial.len()
                ),
                format!(
                    "{faults:>10} faults, {} different ones",
                    report.faults.len()
                ),
            ];
            let stopped = report.stopped.iter();
            out.extend(stopped.map(|(s, n)| format!("{s} ran for too long, {n} times")));
            Ok(out.join("\n"))
        }
    }
}

fn profile(app: &mut World, words: &[&str]) -> Answer {
    let machine = machine_mut(app)?;
    match words.first() {
        Some(&"on") => {
            // What is watched stays so.
            let probe: &mut Probe = machine.probe.get_or_insert_default();
            probe.costs.clear();
            return Ok("measures from now on; `profile` shows it".to_owned());
        }
        Some(&"off") => {
            machine.probe = None;
            return Ok("does not measure any more".to_owned());
        }
        _ => {}
    }
    let probe = (machine.probe.as_ref()).ok_or("nothing is measured; try `profile on`")?;
    let by_steps = words == ["steps"];
    let mut all: Vec<_> = probe.costs.iter().collect();
    if by_steps {
        all.sort_by_key(|(_, cost)| std::cmp::Reverse(cost.steps));
    } else {
        all.sort_by_key(|(_, cost)| std::cmp::Reverse(cost.time));
    }
    let whole: f64 = all.iter().map(|(_, c)| c.time.as_secs_f64()).sum();
    let mut out = vec![format!(
        "{:.1} ms in {} scripts, each without those that it calls",
        whole * 1000.0,
        all.len()
    )];
    out.push("      ms      calls      steps".to_owned());
    out.extend(all.into_iter().map(|(name, cost)| {
        let ms = cost.time.as_secs_f64() * 1000.0;
        format!("{ms:>8.2} {:>10} {:>10} {name}", cost.calls, cost.steps)
    }));
    Ok(cut(out, MOST))
}

fn watch(app: &mut World, words: &[&str]) -> Answer {
    let machine = machine_mut(app)?;
    let program = machine.program.clone();
    let probe = machine.probe.get_or_insert_default();
    if let Some(word) = words.first() {
        let script = word.trim_start_matches("script_");
        if !probe.watched.remove(script) {
            let known = program.script(script);
            known.ok_or_else(|| format!("there is no script {script:?}"))?;
            probe.watched.insert(script.to_owned());
        }
    }
    let all: Vec<&str> = probe.watched.iter().map(String::as_str).collect();
    if all.is_empty() {
        return Ok("no script is watched".to_owned());
    }
    Ok(format!("watches {}; `calls` shows them", all.join(", ")))
}

fn calls(app: &mut World, _: &[&str]) -> Answer {
    let probe = machine(app)?.probe.as_ref();
    let probe = probe.ok_or("no script is watched; try `watch <script>`")?;
    if probe.calls.is_empty() {
        return Ok("no calls yet".to_owned());
    }
    let calls: Vec<&str> = probe.calls.iter().map(String::as_str).collect();
    Ok(calls.join("\n"))
}

/// Runs something and tells what it has changed in the registers and what
/// went wrong.
fn changes(
    machine: &mut Machine<Calradia>,
    act: impl FnOnce(&mut Machine<Calradia>) -> bool,
) -> String {
    let before = machine.state.clone();
    let report = machine.report.clone();
    let messages = machine.host.realm.messages.len();
    let success = act(machine);
    let mut out = vec![if success { "succeeded" } else { "failed" }.to_owned()];
    let state = &machine.state;
    let registers = state.registers.iter().zip(&before.registers).enumerate();
    out.extend(
        registers
            .filter(|(_, (new, old))| new != old)
            .map(|(i, (new, old))| format!("reg{i} = {new}, was {old}")),
    );
    let texts = state.strings.iter().zip(&before.strings).enumerate();
    out.extend(
        texts
            .filter(|(_, (new, old))| new != old)
            .map(|(i, (new, _))| format!("s{i} = {new:?}")),
    );
    let places = state.positions.iter().zip(&before.positions).enumerate();
    out.extend(
        places
            .filter(|(_, (new, old))| new != old)
            .map(|(i, (new, _))| format!("pos{i} = {:?}", new.origin)),
    );
    if state.result != before.result
        && let Some(result) = state.result
    {
        out.push(format!("result {result}"));
    }
    for ((opcode, script, fault), count) in &machine.report.faults {
        let key = (*opcode, script.clone(), fault.clone());
        if report.faults.get(&key) != Some(count) {
            out.push(format!("fault in {script}: {}: {fault}", name(*opcode)));
        }
    }
    for (opcode, unknown) in &machine.report.unknown {
        if report.unknown.get(opcode).map(|u| u.calls) != Some(unknown.calls) {
            out.push(format!("{} is not implemented", name(*opcode)));
        }
    }
    let new = machine.host.realm.messages.iter().skip(messages);
    out.extend(new.map(|m| format!("says {:?}", warhorn_world::links::plain(&m.text))));
    out.join("\n")
}

/// The value of an argument for a script.
fn value(machine: &Machine<Calradia>, module: &Module, text: &str) -> Result<i64, String> {
    use warhorn_script::Argument;
    let raw = listing::read_argument(module, text)?;
    let state = &machine.state;
    Ok(match Argument::new(raw) {
        Argument::Constant { value, .. } => value,
        Argument::Register(index) => state.registers.get(index).copied().unwrap_or(0),
        Argument::Global(index) => state.globals.get(index).copied().unwrap_or(0),
        Argument::Local(_) => 0,
    })
}

fn call(app: &mut World, words: &[&str]) -> Answer {
    let (script, arguments) = words.split_first().ok_or("which script?")?;
    let machine = machine_mut(app)?;
    let module = machine.host.module.clone();
    let script = script.trim_start_matches("script_");
    let index = machine.program.script(script);
    let index = index.ok_or_else(|| format!("there is no script {script:?}"))?;
    let values: Result<Vec<i64>, String> = (arguments.iter())
        .map(|a| value(machine, &module, a))
        .collect();
    let values = values?;
    Ok(changes(machine, |m| m.call(index, &values)))
}

/// Runs one operation as if it stood in a script.
pub fn operate(machine: &mut Machine<Calradia>, words: &[&str]) -> Answer {
    let module = machine.host.module.clone();
    let block = listing::read_operation(&module, words)?;
    let code = Code::new(&block);
    Ok(changes(machine, |m| m.run(&code, "console", &[])))
}

fn operation(app: &mut World, words: &[&str]) -> Answer {
    operate(machine_mut(app)?, words)
}

fn global(app: &mut World, words: &[&str]) -> Answer {
    let machine = machine_mut(app)?;
    let module = machine.host.module.clone();
    let wanted = words.first().ok_or("which one?")?.trim_start_matches('$');
    if let Some(text) = words.get(1) {
        let index = listing::global(&module, wanted);
        let index = index.ok_or_else(|| format!("there is no ${wanted}"))?;
        let value = value(machine, &module, text)?;
        let place = machine.state.globals.get_mut(index);
        *place.ok_or("it has no place")? = value;
        return Ok(format!("${wanted} = {value}"));
    }
    let all = module.variables.iter().zip(&machine.state.globals);
    let mut lines: Vec<String> = Vec::new();
    for (name, value) in all.filter(|(name, _)| name.contains(wanted)) {
        let line = format!("${name} = {value}");
        // The one that was meant comes first.
        if name == wanted {
            lines.insert(0, line);
        } else {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return Err(format!("there is no ${wanted}"));
    }
    Ok(cut(lines, MOST))
}

fn register(app: &mut World, words: &[&str]) -> Answer {
    let machine = machine_mut(app)?;
    let module = machine.host.module.clone();
    let Some(word) = words.first() else {
        let set = machine.state.registers.iter().enumerate();
        let set = set.filter(|(_, value)| **value != 0);
        let lines: Vec<String> = set.map(|(i, value)| format!("reg{i} = {value}")).collect();
        return Ok(lines.join(", "));
    };
    let index: usize = number(word.trim_start_matches("reg"))?;
    if let Some(text) = words.get(1) {
        let value = value(machine, &module, text)?;
        let place = machine.state.registers.get_mut(index);
        *place.ok_or("there is no such register")? = value;
    }
    let value = machine.state.registers.get(index);
    let value = value.ok_or("there is no such register")?;
    Ok(format!("reg{index} = {value}"))
}

fn strings(app: &mut World, words: &[&str]) -> Answer {
    let state = &machine(app)?.state;
    let wanted = words
        .first()
        .map(|w| number::<usize>(w.trim_start_matches('s')));
    let wanted = wanted.transpose()?;
    let all = state.strings.iter().enumerate();
    let lines = all
        .filter(|(i, text)| wanted.map_or(!text.is_empty(), |w| w == *i))
        .map(|(i, text)| format!("s{i} = {text:?}"));
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

fn positions(app: &mut World, words: &[&str]) -> Answer {
    let state = &machine(app)?.state;
    let wanted = words
        .first()
        .map(|w| number::<usize>(w.trim_start_matches("pos")));
    let wanted = wanted.transpose()?;
    let all = state.positions.iter().enumerate();
    let lines = all
        .filter(|(i, p)| wanted.map_or(p.origin != [0.0; 3], |w| w == *i))
        .map(|(i, p)| {
            let [x, y, z] = p.origin;
            let ahead = p.axes[1];
            format!("pos{i} = {x:.2} {y:.2} {z:.2}, looks {ahead:.2?}")
        });
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

/// The kinds of records with slots, and their tags for those that have ids.
pub const SLOTTED: [(&str, Kind, u8); 11] = [
    ("troop", Kind::Troop, listing::TROOP),
    ("party", Kind::Party, listing::PARTY),
    ("faction", Kind::Faction, listing::FACTION),
    ("scene", Kind::Scene, listing::SCENE),
    ("template", Kind::PartyTemplate, listing::TEMPLATE),
    ("agent", Kind::Agent, 0),
    ("quest", Kind::Quest, listing::QUEST),
    ("item", Kind::Item, listing::ITEM),
    ("player", Kind::Player, 0),
    ("team", Kind::Team, 0),
    ("prop", Kind::SceneProp, 0),
];

fn slot(app: &mut World, words: &[&str]) -> Answer {
    let [kind, id, rest @ ..] = words else {
        let kinds: Vec<&str> = SLOTTED.iter().map(|k| k.0).collect();
        return Err(format!("of what? Kinds are {}", kinds.join(", ")));
    };
    let machine = machine_mut(app)?;
    let module = machine.host.module.clone();
    let found = SLOTTED.iter().find(|k| k.0 == *kind);
    let (_, kind, tag) = found.ok_or_else(|| format!("{kind:?} have no slots"))?;
    let object = match id.parse::<i64>() {
        Ok(number) => number,
        Err(_) => {
            listing::locate(&module, *tag, id).ok_or_else(|| format!("there is no {id:?}"))? as i64
        }
    };
    let slots = &mut machine.state.slots;
    match rest {
        [] => {
            let all = slots.of(*kind, object);
            let lines: Vec<String> = all
                .map(|(slot, value)| format!("{slot} = {value}"))
                .collect();
            if lines.is_empty() {
                return Ok("all its slots are 0".to_owned());
            }
            Ok(cut(lines, 200))
        }
        [slot] => {
            let slot = number(slot)?;
            Ok(format!("{slot} = {}", slots.get(*kind, object, slot)))
        }
        [slot, value, ..] => {
            let (slot, value) = (number(slot)?, number(value)?);
            slots.set(*kind, object, slot, value);
            Ok(format!("{slot} = {}", slots.get(*kind, object, slot)))
        }
    }
}

fn hash(app: &mut World, _: &[&str]) -> Answer {
    Ok(format!("{:016x}", machine(app)?.hash()))
}
