//! Runs code: control flow, calls and access to arguments.

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Instant;

use crate::code::{Argument, Code, STOP, Step, tag};
use crate::state::{Digest, REGISTERS};
use crate::triggers::Clock;
use crate::{
    Each, Entry, Fault, Host, Position, Probe, Program, Report, State, Status, expand, op,
    operations,
};

/// No operation has a higher number.
const OPCODES: u32 = 4096;
/// Scripts that call each other deeper than this are stopped.
const MAX_DEPTH: usize = 200;
/// Operations that may run before control returns to the engine.
const MAX_STEPS: u64 = 300_000_000;

pub struct Machine<H> {
    pub program: Arc<Program>,
    pub state: State,
    pub host: H,
    pub report: Report,
    /// Measures the scripts, if someone wants to know.
    pub probe: Option<Box<Probe>>,
    pub(crate) clock: Clock,
    /// What runs each operation, by its number.
    entries: Vec<Option<Entry<H>>>,
    depth: usize,
    limit: u64,
    /// Code that is to be put off stops after this many steps.
    pause: u64,
    /// The scripts that were running then, the innermost first.
    paused: Vec<Paused>,
}

/// A script that has stopped in its middle.
#[derive(Debug, Clone)]
struct Paused {
    /// Its number, if it is one and not a trigger.
    script: usize,
    frame: Frame,
    loops: Vec<Loop>,
    chain: bool,
    at: usize,
}

/// Code that takes too long for one moment and goes on later. It keeps its
/// own registers, so that whatever runs in between does not disturb it.
#[derive(Debug, Clone)]
pub struct Task {
    paused: Vec<Paused>,
    apart: Apart,
}

/// What belongs to running code, but lies in the state for all to use.
#[derive(Debug, Clone)]
struct Apart {
    registers: Vec<i64>,
    strings: Vec<String>,
    positions: Vec<Position>,
    trigger: Vec<i64>,
    multiplier: i64,
}

/// How code has ended.
#[derive(Debug, Clone, PartialEq)]
enum End {
    Over(bool),
    /// It is in `paused`.
    Paused,
}

/// How code has ended that may be put off.
#[derive(Debug, Clone)]
pub enum Progress {
    /// Whether it ran to its end.
    Over(bool),
    Later(Task),
}

/// The variables of one running script.
#[derive(Debug, Clone)]
struct Frame {
    locals: Vec<i64>,
    parameters: Vec<i64>,
}

/// What an operation can see: its arguments and the state of the machine.
pub struct Call<'a> {
    pub state: &'a mut State,
    program: &'a Program,
    frame: &'a mut Frame,
    arguments: &'a [Argument],
}

/// A loop that is running.
#[derive(Debug, Clone)]
struct Loop {
    /// The step that opened it.
    open: usize,
    /// The last value of the loop. It is kept apart from the variable, because
    /// scripts use the variable for other things inside the loop.
    last: Option<i64>,
}

/// Operations that the machine runs itself.
pub(crate) fn is_control(opcode: u32) -> bool {
    crate::code::opens(opcode) || matches!(opcode, op::call_script | op::try_end | op::else_try)
}

impl<H: Host> Machine<H> {
    pub fn new(program: Arc<Program>, host: H, seed: u64) -> Self {
        Self {
            state: State::new(program.globals(), seed),
            clock: Clock::new(&program, host.first_hour()),
            entries: (0..OPCODES)
                .map(|o| operations::find(o).or_else(|| H::find(o)))
                .collect(),
            program,
            host,
            report: Report::default(),
            probe: None,
            depth: 0,
            limit: MAX_STEPS,
            pause: u64::MAX,
            paused: Vec::new(),
        }
    }

    /// Calls a script. Returns whether it ran to its end; a condition that
    /// fails outside any `try` ends a script early.
    pub fn call(&mut self, script: usize, parameters: &[i64]) -> bool {
        self.limit = self.report.steps + MAX_STEPS;
        let program = Arc::clone(&self.program);
        self.script(&program, script, parameters) == End::Over(true)
    }

    /// Runs code that is not a script, such as a trigger. `name` is for the
    /// report. The code of tableaux reads its parameters the way scripts do.
    pub fn run(&mut self, code: &Code, name: &str, parameters: &[i64]) -> bool {
        self.limit = self.report.steps + MAX_STEPS;
        self.state.trigger = parameters.to_vec();
        self.state.result = None;
        self.state.result_text = None;
        let program = Arc::clone(&self.program);
        self.execute(&program, code, name, usize::MAX, parameters) == End::Over(true)
    }

    /// Runs code, but puts it off after a number of steps. It counts steps and
    /// not time, so that the same battle always goes the same way.
    pub fn run_for(&mut self, code: &Code, name: &str, steps: u64) -> Progress {
        self.pause = self.report.steps.saturating_add(steps);
        let success = self.run(code, name, &[]);
        self.pause = u64::MAX;
        if self.paused.is_empty() {
            return Progress::Over(success);
        }
        let apart = self.state_apart();
        Progress::Later(Task {
            paused: std::mem::take(&mut self.paused),
            apart,
        })
    }

    /// Goes on with code that was put off.
    pub fn go_on(&mut self, code: &Code, name: &str, task: Task, steps: u64) -> Progress {
        let others = self.state_apart();
        self.put_back(task.apart);
        self.paused = task.paused;
        self.limit = self.report.steps + MAX_STEPS;
        self.pause = self.report.steps.saturating_add(steps);
        let program = Arc::clone(&self.program);
        let end = self.execute(&program, code, name, usize::MAX, &[]);
        self.pause = u64::MAX;
        let apart = self.state_apart();
        self.put_back(others);
        match end {
            End::Over(success) => Progress::Over(success),
            End::Paused => Progress::Later(Task {
                paused: std::mem::take(&mut self.paused),
                apart,
            }),
        }
    }

    fn state_apart(&self) -> Apart {
        let state = &self.state;
        Apart {
            registers: state.registers.clone(),
            strings: state.strings.clone(),
            positions: state.positions.clone(),
            trigger: state.trigger.clone(),
            multiplier: state.multiplier,
        }
    }

    fn put_back(&mut self, apart: Apart) {
        let state = &mut self.state;
        state.registers = apart.registers;
        state.strings = apart.strings;
        state.positions = apart.positions;
        state.trigger = apart.trigger;
        state.multiplier = apart.multiplier;
    }

    fn script(&mut self, program: &Program, index: usize, parameters: &[i64]) -> End {
        let Some((name, code)) = program.scripts.get(index) else {
            let fault = Fault(format!("there is no script {index}"));
            self.report.fault(op::call_script, "", fault);
            return End::Over(false);
        };
        if self.depth >= MAX_DEPTH {
            let fault = Fault::from("scripts call each other too deep");
            self.report.fault(op::call_script, name, fault);
            return End::Over(false);
        }
        self.depth += 1;
        let end = self.execute(program, code, name, index, parameters);
        self.depth -= 1;
        end
    }

    fn execute(
        &mut self,
        program: &Program,
        code: &Code,
        name: &str,
        script: usize,
        parameters: &[i64],
    ) -> End {
        let Some(probe) = &mut self.probe else {
            return self.follow(program, code, name, script, parameters);
        };
        let (outer, steps, begun) = (probe.begin(), self.report.steps, Instant::now());
        let end = self.follow(program, code, name, script, parameters);
        let whole = (self.report.steps - steps, begun.elapsed());
        if let Some(probe) = &mut self.probe {
            probe.end(name, parameters, end == End::Over(true), outer, whole);
        }
        end
    }

    fn follow(
        &mut self,
        program: &Program,
        code: &Code,
        name: &str,
        script: usize,
        parameters: &[i64],
    ) -> End {
        // Goes on where it was, if it was put off. `chain` is whether a
        // condition of the current "this or next" chain succeeded.
        let Paused {
            mut frame,
            mut loops,
            mut chain,
            mut at,
            ..
        } = self.paused.pop().unwrap_or_else(|| Paused {
            script,
            frame: Frame {
                locals: vec![0; code.locals],
                parameters: parameters.to_vec(),
            },
            loops: Vec::new(),
            chain: false,
            at: 0,
        });
        while let Some(step) = code.steps.get(at) {
            if self.report.steps >= self.pause && self.paused.is_empty() {
                self.paused.push(Paused {
                    script,
                    frame,
                    loops,
                    chain,
                    at,
                });
                return End::Paused;
            }
            if self.report.steps >= self.limit {
                // Only the innermost script is to blame; its callers stop too.
                if self.report.steps == self.limit {
                    *self.report.stopped.entry(name.to_owned()).or_default() += 1;
                    self.report.steps += 1;
                }
                return End::Over(false);
            }
            self.report.steps += 1;
            match step.opcode {
                op::try_begin => {
                    at += 1;
                    continue;
                }
                op::else_try => {
                    at = step.end;
                    continue;
                }
                op::try_end => {
                    at = match loops.last_mut() {
                        Some(running) if running.open == step.open => {
                            let opener = &code.steps[step.open];
                            if self.advance(program, opener, &mut frame, running) {
                                step.open + 1
                            } else {
                                loops.pop();
                                at + 1
                            }
                        }
                        _ => at + 1,
                    };
                    continue;
                }
                opcode if crate::code::opens(opcode) => {
                    let mut running = Loop {
                        open: at,
                        last: None,
                    };
                    if self.advance(program, step, &mut frame, &mut running) {
                        loops.push(running);
                        at += 1;
                    } else if step.end == STOP {
                        break;
                    } else {
                        at = step.end + 1;
                    }
                    continue;
                }
                _ => {}
            }
            let success = match self.step(program, step, &mut frame, name) {
                End::Over(success) => success != step.negated,
                End::Paused => {
                    // This step is not over until the script in it is.
                    self.paused.push(Paused {
                        script,
                        frame,
                        loops,
                        chain,
                        at,
                    });
                    return End::Paused;
                }
            };
            if step.this_or_next {
                chain |= success;
                at += 1;
                continue;
            }
            if success | std::mem::take(&mut chain) {
                at += 1;
            } else if step.fail == STOP {
                return End::Over(false);
            } else {
                at = step.fail;
            }
        }
        End::Over(true)
    }

    /// Runs a step that does not control the flow.
    fn step(&mut self, program: &Program, step: &Step, frame: &mut Frame, name: &str) -> End {
        if let Some(inner) = self.paused.last().map(|p| p.script) {
            // The script that this step has called goes on. Its variables are
            // there already.
            return self.script(program, inner, &[]);
        }
        let mut call = Call {
            state: &mut self.state,
            program,
            frame,
            arguments: &step.arguments,
        };
        if step.opcode == op::call_script {
            let values: Result<Vec<i64>, Fault> =
                (0..call.arguments.len()).map(|i| call.int(i)).collect();
            return match values.as_deref() {
                Ok([script, parameters @ ..]) => self.script(program, *script as usize, parameters),
                _ => {
                    let fault = Fault::from("no script given");
                    self.report.fault(step.opcode, name, fault);
                    End::Over(false)
                }
            };
        }
        let entry = self.entries.get(step.opcode as usize);
        let condition = || crate::named(step.opcode).is_some_and(|n| n.condition);
        let Some(Some(entry)) = entry else {
            self.report.unknown(step.opcode, name);
            return End::Over(!condition());
        };
        if entry.status == Status::Partial {
            *self.report.partial.entry(step.opcode).or_default() += 1;
        }
        End::Over(match (entry.run)(&mut self.host, &mut call) {
            Ok(success) => success,
            Err(fault) => {
                self.report.fault(step.opcode, name, fault);
                !condition()
            }
        })
    }

    /// Starts a loop or moves it on. Returns whether its body runs again.
    fn advance(
        &mut self,
        program: &Program,
        opener: &Step,
        frame: &mut Frame,
        running: &mut Loop,
    ) -> bool {
        let mut call = Call {
            state: &mut self.state,
            program,
            frame,
            arguments: &opener.arguments,
        };
        let int = |call: &Call, i| call.int(i).unwrap_or(0);
        // Both limits are read again each time: scripts leave a loop early by
        // changing the variable that holds its limit.
        let (value, more) = match opener.opcode {
            op::try_for_range => {
                let value = match running.last {
                    None => int(&call, 1),
                    Some(last) => last.wrapping_add(1),
                };
                (value, value < int(&call, 2))
            }
            op::try_for_range_backwards => {
                let above = running.last.unwrap_or_else(|| int(&call, 2));
                let value = above.wrapping_sub(1);
                (value, value >= int(&call, 1))
            }
            opcode => {
                let each = match opcode {
                    op::try_for_agents => Each::Agent,
                    op::try_for_prop_instances => Each::PropInstance,
                    op::try_for_players => Each::Player,
                    _ => Each::Party,
                };
                let arguments: Vec<i64> =
                    (1..call.arguments.len()).map(|i| int(&call, i)).collect();
                match self.host.next(each, running.last, &arguments) {
                    Some(value) => (value, true),
                    None => return false,
                }
            }
        };
        // After the last pass the variable keeps the value it had there. A loop
        // without passes leaves the first one.
        let sets = more || running.last.is_none();
        running.last = Some(value);
        (!sets || call.set(0, value).is_ok()) && more
    }
}

impl<H: Host + Hash> Machine<H> {
    /// A number that is equal only if all state is equal.
    pub fn hash(&self) -> u64 {
        let mut digest = Digest::default();
        self.state.hash(&mut digest);
        self.host.hash(&mut digest);
        digest.finish()
    }
}

impl Call<'_> {
    pub fn has(&self, index: usize) -> bool {
        index < self.arguments.len()
    }

    /// The value of an argument.
    pub fn int(&self, index: usize) -> Result<i64, Fault> {
        let Some(argument) = self.arguments.get(index) else {
            return Err(Fault(format!("argument {index} is missing")));
        };
        let value = match *argument {
            Argument::Constant { value, .. } => return Ok(value),
            Argument::Register(i) => self.state.registers.get(i),
            Argument::Global(i) => self.state.globals.get(i),
            Argument::Local(i) => self.frame.locals.get(i),
        };
        value.copied().ok_or_else(|| {
            Fault(format!(
                "argument {index} names a variable that does not exist"
            ))
        })
    }

    /// The value of an argument that may be left out.
    pub fn int_or(&self, index: usize, default: i64) -> Result<i64, Fault> {
        if self.has(index) {
            self.int(index)
        } else {
            Ok(default)
        }
    }

    /// An argument that stands for a fraction.
    pub fn fixed(&self, index: usize) -> Result<f64, Fault> {
        Ok(self.state.from_fixed(self.int(index)?))
    }

    /// Stores a value in the variable that an argument names.
    pub fn set(&mut self, index: usize, value: i64) -> Result<(), Fault> {
        let place = match self.arguments.get(index) {
            Some(&Argument::Register(i)) => self.state.registers.get_mut(i),
            Some(&Argument::Global(i)) => self.state.globals.get_mut(i),
            Some(&Argument::Local(i)) => self.frame.locals.get_mut(i),
            _ => None,
        };
        *place.ok_or_else(|| Fault(format!("argument {index} cannot be changed")))? = value;
        Ok(())
    }

    /// Stores a fraction.
    pub fn set_fixed(&mut self, index: usize, value: f64) -> Result<(), Fault> {
        self.set(index, self.state.to_fixed(value))
    }

    /// A parameter of the running script, if it was given.
    pub fn parameter(&self, index: usize) -> Option<i64> {
        self.frame.parameters.get(index).copied()
    }

    /// The number of a register that an argument names, whether it is written
    /// as a register or as a number.
    pub fn register(&self, index: usize) -> Result<usize, Fault> {
        let number = match self.arguments.get(index) {
            Some(&Argument::Register(i)) => i,
            _ => usize::try_from(self.int(index)?).unwrap_or(usize::MAX),
        };
        if number < REGISTERS {
            Ok(number)
        } else {
            Err(Fault(format!("there is no register {number}")))
        }
    }

    pub fn position(&self, index: usize) -> Result<Position, Fault> {
        Ok(self.state.positions[self.register(index)?])
    }

    pub fn set_position(&mut self, index: usize, position: Position) -> Result<(), Fault> {
        let register = self.register(index)?;
        self.state.positions[register] = position;
        Ok(())
    }

    /// Whether an argument is written as a number that names nothing.
    pub fn is_plain(&self, index: usize) -> bool {
        matches!(
            self.arguments.get(index),
            Some(Argument::Constant { tag: 0, .. })
        )
    }

    /// Text from the module, with its braces filled in.
    pub fn module_text(&self, host: &impl Host, index: usize) -> Result<String, Fault> {
        let quick = matches!(
            self.arguments.get(index),
            Some(Argument::Constant {
                tag: tag::QUICK_STRING,
                ..
            })
        );
        let list = if quick {
            &self.program.quick_strings
        } else {
            &self.program.strings
        };
        let number = self.int(index)?;
        let text = usize::try_from(number).ok().and_then(|n| list.get(n));
        let text = text.ok_or_else(|| Fault(format!("there is no string {number}")))?;
        Ok(expand(text, self.state, host))
    }

    /// Text from the module or, if the argument is a small plain number, from
    /// a string register.
    pub fn text(&self, host: &impl Host, index: usize) -> Result<String, Fault> {
        let written = matches!(
            self.arguments.get(index),
            Some(Argument::Constant {
                tag: tag::STRING | tag::QUICK_STRING,
                ..
            })
        );
        match self.register(index) {
            Ok(register) if !written => Ok(self.state.strings[register].clone()),
            _ => self.module_text(host, index),
        }
    }

    pub fn set_text(&mut self, index: usize, text: String) -> Result<(), Fault> {
        let register = self.register(index)?;
        self.state.strings[register] = text;
        Ok(())
    }
}
