//! Triggers of the campaign: code that runs at intervals of game time. The
//! triggers of a mission work the same way, in seconds. When they run is
//! described in `docs/specs/triggers-and-callbacks.md`, "Times".
//!
//! Not confirmed: the order of simple and full triggers that are due at the
//! same time (here: simple triggers first, both in file order), and when those
//! of the campaign run first (here: after one interval, counted from hour
//! zero, which in Native is six hours before the campaign begins). Those of a
//! mission begin at a random moment of their first interval, see
//! [`Schedule::scatter`].

use std::sync::Arc;

use warhorn_formats::text::FullTrigger;

use crate::program::Delayed;
use crate::{Damaged, Host, Machine, Program, Progress, Random, Reader, Store, Task, stored};

/// Rearm intervals from this on mean "never again".
const ONCE: f32 = 100_000_000.0;

/// Seconds after the beginning of a mission at which it has started: the event
/// of that runs then, and the triggers of every frame for the first time.
pub const MISSION_START: f64 = 0.2;

#[derive(Debug, Clone, Default)]
struct Pending {
    /// When the conditions are checked next.
    check: f64,
    /// When the consequences run, if the conditions have succeeded.
    run: Option<f64>,
}

/// When each trigger of a list runs.
#[derive(Clone)]
pub struct Schedule {
    triggers: Arc<Vec<Delayed>>,
    /// Who the triggers belong to, for the report.
    owner: String,
    now: f64,
    pending: Vec<Pending>,
    /// Which presses of keys each trigger saw when it looked last. A trigger
    /// sees every press once, however long it has not looked. Input, not
    /// state.
    seen: Vec<Option<(u64, u64)>>,
    /// Triggers that take long and go on with the next steps of time.
    slow: Vec<Slow>,
}

/// What a full trigger is waiting for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Due {
    /// Negative for an event.
    pub interval: f32,
    pub delay: f32,
    pub rearm: f32,
    /// How long until the conditions are checked, or until an event is heard
    /// again. Infinite if never.
    pub check: f64,
    /// How long until the consequences run, if the conditions have succeeded.
    pub run: Option<f64>,
}

/// A trigger that was put off.
#[derive(Debug, Clone)]
struct Slow {
    trigger: usize,
    /// Whether it still has to find out if it applies.
    asks: bool,
    task: Task,
}

/// How many steps a trigger may take before the rest is put off, and how many
/// all of those then get each time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patience {
    pub first: u64,
    pub then: u64,
}

impl Patience {
    /// Every trigger runs to its end at once.
    pub const ENDLESS: Self = Self {
        first: u64::MAX,
        then: u64::MAX,
    };
}

impl Default for Schedule {
    fn default() -> Self {
        Self::of(Arc::default(), String::new(), 0.0)
    }
}

impl Schedule {
    pub fn new(triggers: &[FullTrigger], owner: &str) -> Self {
        let triggers = triggers.iter().map(Delayed::new).collect();
        Self::of(Arc::new(triggers), format!("{owner} "), 0.0)
    }

    fn of(triggers: Arc<Vec<Delayed>>, owner: String, now: f64) -> Self {
        let pending = (triggers.iter())
            .map(|t| Pending {
                check: f64::from(t.check.max(0.0)),
                run: None,
            })
            .collect();
        Self {
            triggers,
            owner,
            now,
            seen: Vec::new(),
            pending,
            slow: Vec::new(),
        }
    }

    /// Sets the first checks as at the beginning of a mission: every timed
    /// trigger at a random moment before its first interval is over, and those
    /// of every frame from [`MISSION_START`] on.
    pub fn scatter(&mut self, random: &mut Random) {
        for (pending, trigger) in self.pending.iter_mut().zip(self.triggers.iter()) {
            if trigger.check > 0.0 {
                pending.check = f64::from(trigger.check) * f64::from(random.unit());
            } else if trigger.check == 0.0 {
                pending.check = MISSION_START;
            }
        }
    }

    /// What every trigger is waiting for, in the order of the file.
    pub fn due(&self) -> impl Iterator<Item = Due> + '_ {
        let left = |at: f64| (at - self.now).max(0.0);
        (self.triggers.iter().zip(&self.pending)).map(move |(trigger, pending)| Due {
            interval: trigger.check,
            delay: trigger.delay,
            rearm: trigger.rearm,
            check: left(pending.check),
            run: pending.run.map(left),
        })
    }

    /// How many triggers were put off and are not over yet.
    pub fn slow(&self) -> usize {
        self.slow.len()
    }

    /// Lets time pass and runs every trigger that is due.
    pub fn pass<H: Host>(&mut self, machine: &mut Machine<H>, amount: f64) {
        self.pass_within(machine, amount, Patience::ENDLESS);
    }

    /// The same, but triggers that take too long go on the next time. Until
    /// then they do not begin anew. In a battle of thousands some scripts of
    /// the game compare everyone with everyone.
    pub fn pass_within<H: Host>(
        &mut self,
        machine: &mut Machine<H>,
        amount: f64,
        patience: Patience,
    ) {
        self.now += amount;
        let now = self.now;
        let triggers = Arc::clone(&self.triggers);
        self.go_on(machine, &triggers, patience.then);
        for (index, trigger) in triggers.iter().enumerate() {
            if self.slow.iter().any(|slow| slow.trigger == index) {
                continue;
            }
            let name = || format!("{}trigger {index}", self.owner);
            let steps = patience.first;
            let pending = &mut self.pending[index];
            if pending.run.is_none() {
                // Negative intervals are events, not times.
                if trigger.check < 0.0 || pending.check > now {
                    continue;
                }
                pending.check = now + f64::from(trigger.check);
                let window = look(&mut self.seen, index, machine.host.presses());
                machine.host.watch_presses(Some(window));
                let progress = machine.run_for(&trigger.conditions, &name(), steps);
                machine.host.watch_presses(None);
                match progress {
                    Progress::Over(false) => continue,
                    Progress::Over(true) => {}
                    Progress::Later(task) => {
                        self.slow.push(Slow {
                            trigger: index,
                            asks: true,
                            task,
                        });
                        continue;
                    }
                }
                pending.run = Some(now + f64::from(trigger.delay));
            }
            if pending.run.is_some_and(|run| run <= now) {
                pending.run = None;
                // It sleeps, and then waits for its interval again.
                pending.check = after(now, trigger.check + trigger.rearm.max(0.0), trigger);
                machine
                    .host
                    .watch_presses(self.seen.get(index).copied().flatten());
                let progress = machine.run_for(&trigger.consequences, &name(), steps);
                machine.host.watch_presses(None);
                if let Progress::Later(task) = progress {
                    self.slow.push(Slow {
                        trigger: index,
                        asks: false,
                        task,
                    });
                }
            }
        }
    }

    /// Goes on with the triggers that were put off, the oldest first.
    fn go_on<H: Host>(&mut self, machine: &mut Machine<H>, triggers: &[Delayed], steps: u64) {
        let until = machine.report.steps.saturating_add(steps);
        for slow in std::mem::take(&mut self.slow) {
            let left = until.saturating_sub(machine.report.steps);
            if left == 0 {
                self.slow.push(slow);
                continue;
            }
            let (index, asks) = (slow.trigger, slow.asks);
            let trigger = &triggers[index];
            let code = if asks {
                &trigger.conditions
            } else {
                &trigger.consequences
            };
            let name = format!("{}trigger {index}", self.owner);
            machine
                .host
                .watch_presses(self.seen.get(index).copied().flatten());
            let progress = machine.go_on(code, &name, slow.task, left);
            machine.host.watch_presses(None);
            match progress {
                Progress::Later(task) => self.slow.push(Slow { task, ..slow }),
                Progress::Over(true) if asks => {
                    self.pending[index].run = Some(self.now + f64::from(trigger.delay));
                }
                Progress::Over(_) => {}
            }
        }
    }

    /// Runs the triggers that wait for an event. Returns what they answered.
    /// An event has no delay, but after its consequences the trigger does not
    /// hear it again until it is rearmed.
    pub fn event<H: Host>(
        &mut self,
        machine: &mut Machine<H>,
        event: f32,
        parameters: &[i64],
    ) -> Option<i64> {
        let mut answer = None;
        let now = self.now;
        for (index, trigger) in self.triggers.iter().enumerate() {
            let pending = &mut self.pending[index];
            if trigger.check == event && pending.check <= now {
                let name = format!("{}trigger {index}", self.owner);
                let passes = machine.run(&trigger.conditions, &name, parameters);
                answer = machine.state.result.or(answer);
                if passes {
                    pending.check = after(now, trigger.rearm.max(0.0), trigger);
                    machine.run(&trigger.consequences, &name, parameters);
                    answer = machine.state.result.or(answer);
                }
            }
        }
        answer
    }
}

/// The presses that a trigger sees that looks now, and remembers them: those
/// after what it saw last. One that has not looked yet sees all that the host
/// still remembers.
fn look(seen: &mut Vec<Option<(u64, u64)>>, index: usize, frame: (u64, u64)) -> (u64, u64) {
    if seen.len() <= index {
        seen.resize(index + 1, None);
    }
    let after = seen[index].map_or(0, |(_, upto)| upto);
    *seen[index].insert((after, frame.1))
}

/// When a trigger wakes up whose consequences have run now.
fn after(now: f64, sleep: f32, trigger: &Delayed) -> f64 {
    if trigger.rearm >= ONCE {
        f64::INFINITY
    } else {
        now + f64::from(sleep)
    }
}

stored!(Pending { check, run });

#[derive(Default)]
pub(crate) struct Clock {
    hours: f64,
    /// When each simple trigger runs next.
    simple: Vec<f64>,
    /// As in [Schedule].
    simple_seen: Vec<Option<(u64, u64)>>,
    full: Schedule,
}

impl Clock {
    pub(crate) fn new(program: &Program, hours: f64) -> Self {
        Self {
            hours,
            simple: (program.simple_triggers.iter())
                .map(|(interval, _)| f64::from(interval.max(0.0)))
                .collect(),
            simple_seen: Vec::new(),
            full: Schedule::of(Arc::clone(&program.triggers), String::new(), hours),
        }
    }
}

impl<H: Host> Machine<H> {
    /// Writes down when every trigger of the campaign runs next.
    pub fn store_clock(&self, out: &mut Vec<u8>) {
        let Clock {
            hours,
            simple,
            simple_seen: _,
            full,
        } = &self.clock;
        hours.store(out);
        simple.store(out);
        full.now.store(out);
        full.pending.store(out);
    }

    /// Reads what [`Self::store_clock`] has written for the same module.
    pub fn restore_clock(&mut self, from: &mut Reader) -> Result<(), Damaged> {
        let hours = f64::restore(from)?;
        let simple = Vec::<f64>::restore(from)?;
        let now = f64::restore(from)?;
        let pending = Vec::<Pending>::restore(from)?;
        let clock = &mut self.clock;
        if simple.len() != clock.simple.len() || pending.len() != clock.full.pending.len() {
            return Err(Damaged("the module has other triggers"));
        }
        (clock.hours, clock.simple) = (hours, simple);
        (clock.full.now, clock.full.pending) = (now, pending);
        Ok(())
    }

    /// The full triggers of the campaign.
    pub fn triggers(&self) -> &Schedule {
        &self.clock.full
    }

    /// What the clock of the campaign shows, in hours.
    pub fn hours(&self) -> f64 {
        self.clock.hours
    }

    /// Lets campaign time pass and runs every trigger that is due.
    pub fn pass(&mut self, hours: f64) {
        self.clock.hours += hours;
        let now = self.clock.hours;
        self.host.set_hours(now);
        let program = Arc::clone(&self.program);
        for (index, (interval, code)) in program.simple_triggers.iter().enumerate() {
            // Negative intervals are events, not times.
            if *interval < 0.0 || self.clock.simple[index] > now {
                continue;
            }
            self.clock.simple[index] = now + f64::from(*interval);
            let window = look(&mut self.clock.simple_seen, index, self.host.presses());
            self.host.watch_presses(Some(window));
            self.run(code, &format!("simple trigger {index}"), &[]);
            self.host.watch_presses(None);
        }
        let mut full = std::mem::take(&mut self.clock.full);
        full.pass(self, hours);
        self.clock.full = full;
    }

    /// Runs the simple triggers that wait for an event.
    pub fn event(&mut self, event: f32, parameters: &[i64]) {
        let program = Arc::clone(&self.program);
        for (index, (interval, code)) in program.simple_triggers.iter().enumerate() {
            if *interval == event {
                self.run(code, &format!("simple trigger {index}"), parameters);
            }
        }
    }
}
