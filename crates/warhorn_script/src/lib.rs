//! Runs the compiled scripts of Warband modules.
//!
//! The machine knows control flow, numbers, strings, positions and slots.
//! Everything else belongs to a [`Host`]: the campaign, a mission, a scene
//! prop. An operation that nobody knows is reported and skipped.

mod code;
mod machine;
mod names;
mod operations;
mod position;
mod probe;
mod program;
mod report;
mod state;
mod store;
mod template;
mod triggers;

pub use code::{Argument, Code, tag};
pub use machine::{Call, Machine, Progress, Task};
pub use names::{Name, OPERATIONS, name, named, op};
pub use position::Position;
pub use probe::{Cost, Probe};
pub use program::{Program, blocks};
pub use report::{Fault, Report, Unknown};
pub use state::{Digest, Kind, REGISTERS, Random, Slots, State};
pub use store::{Damaged, Reader, Store};
pub use template::expand;
pub use triggers::{Due, MISSION_START, Patience, Schedule};

/// How well an operation is implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Does what the original is known to do.
    Done,
    /// Runs, but leaves something out or estimates it.
    Partial,
    /// Not implemented: reported and skipped.
    Missing,
}

/// Whether the operation succeeded; only failure changes what runs next.
pub type Outcome = Result<bool, Fault>;
pub type Run<H> = fn(&mut H, &mut Call) -> Outcome;

/// The usual end of an operation that is not a condition.
pub const OK: Outcome = Ok(true);

/// An operation and how good it is.
pub struct Entry<H> {
    pub status: Status,
    pub run: Run<H>,
}

pub fn done<H>(run: Run<H>) -> Entry<H> {
    Entry {
        status: Status::Done,
        run,
    }
}

pub fn partial<H>(run: Run<H>) -> Entry<H> {
    Entry {
        status: Status::Partial,
        run,
    }
}

/// What the loops over things go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Each {
    Party,
    Agent,
    PropInstance,
    Player,
}

/// What scripts act on: the only way from a script to the world.
pub trait Host: Sized {
    fn find(opcode: u32) -> Option<Entry<Self>>;

    /// Whether slots can be attached to this record.
    fn exists(&self, _kind: Kind, id: i64) -> bool {
        id >= 0
    }

    /// The first thing after `last` that a loop should visit. `arguments` are
    /// the loop's own, after its variable.
    fn next(&self, _each: Each, _last: Option<i64>, _arguments: &[i64]) -> Option<i64> {
        None
    }

    fn player_name(&self) -> String {
        "Player".to_owned()
    }

    fn player_is_female(&self) -> bool {
        false
    }

    /// What the clock of the campaign shows when time begins to pass.
    fn first_hour(&self) -> f64 {
        0.0
    }

    /// Tells the world what the clock of the campaign shows.
    fn set_hours(&mut self, _hours: f64) {}

    /// The numbers of the presses of keys of this frame: after the first, up
    /// to the second.
    fn presses(&self) -> (u64, u64) {
        (0, 0)
    }

    /// Lets the code that runs next see the presses of keys after the first
    /// number, up to the second. `None` for those of this frame.
    fn watch_presses(&mut self, _window: Option<(u64, u64)>) {}
}

/// A host without a world.
pub struct Nothing;

impl Host for Nothing {
    fn find(_opcode: u32) -> Option<Entry<Self>> {
        None
    }
}

/// How well an operation is implemented when scripts act on `H`.
pub fn status<H: Host>(opcode: u32) -> Status {
    if machine::is_control(opcode) {
        return Status::Done;
    }
    operations::find::<H>(opcode)
        .or_else(|| H::find(opcode))
        .map_or(Status::Missing, |entry| entry.status)
}
