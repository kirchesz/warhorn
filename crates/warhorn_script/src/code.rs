//! Turns a parsed block into code whose jumps are already known.

use warhorn_formats::text::Block;

use crate::op;

/// Where a failed condition outside any `try` goes: the block ends.
pub(crate) const STOP: usize = usize::MAX;

const TAG_SHIFT: u32 = 56;
const REGISTER: u8 = 1;
const GLOBAL: u8 = 2;
const LOCAL: u8 = 17;

/// What the high byte of a constant says about it.
pub mod tag {
    pub const STRING: u8 = 3;
    pub const SCRIPT: u8 = 13;
    pub const QUICK_STRING: u8 = 22;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Argument {
    /// A number, or a record of the module whose kind is in the tag. Scripts
    /// only ever see the number.
    Constant {
        tag: u8,
        value: i64,
    },
    Register(usize),
    Global(usize),
    Local(usize),
}

impl Argument {
    pub fn new(raw: i64) -> Self {
        // A negative number has all high bits set; that is not a tag.
        let tag = if raw < 0 { 0 } else { (raw >> TAG_SHIFT) as u8 };
        let value = if tag == 0 {
            raw
        } else {
            raw & ((1 << TAG_SHIFT) - 1)
        };
        match tag {
            REGISTER => Self::Register(value as usize),
            GLOBAL => Self::Global(value as usize),
            LOCAL => Self::Local(value as usize),
            _ => Self::Constant { tag, value },
        }
    }

    /// The number that stands for it in a module.
    pub fn raw(self) -> i64 {
        let (tag, value) = match self {
            Self::Constant { tag, value } => (tag, value),
            Self::Register(index) => (REGISTER, index as i64),
            Self::Global(index) => (GLOBAL, index as i64),
            Self::Local(index) => (LOCAL, index as i64),
        };
        value | i64::from(tag) << TAG_SHIFT
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Step {
    pub opcode: u32,
    pub negated: bool,
    pub this_or_next: bool,
    pub arguments: Box<[Argument]>,
    /// Where to go if this fails.
    pub fail: usize,
    /// The `try_end` of the block this opens, or of the block it is in.
    pub end: usize,
    /// For `try_end`: what opened the block.
    pub open: usize,
}

/// A block that is ready to run.
#[derive(Debug, Clone, Default)]
pub struct Code {
    pub(crate) steps: Vec<Step>,
    pub(crate) locals: usize,
    /// Whether every block that opens also closes.
    pub balanced: bool,
}

pub(crate) fn opens(opcode: u32) -> bool {
    matches!(
        opcode,
        op::try_begin
            | op::try_for_range
            | op::try_for_range_backwards
            | op::try_for_parties
            | op::try_for_agents
            | op::try_for_prop_instances
            | op::try_for_players
    )
}

impl Code {
    pub fn new(block: &Block) -> Self {
        let mut steps: Vec<Step> = block
            .iter()
            .map(|o| Step {
                opcode: o.opcode,
                negated: o.negated,
                this_or_next: o.this_or_next,
                arguments: o.arguments.iter().map(|&a| Argument::new(a)).collect(),
                fail: STOP,
                end: STOP,
                open: STOP,
            })
            .collect();
        let missing = close_all(&mut steps);
        let extra = link(&mut steps);
        let locals = steps
            .iter()
            .flat_map(|s| &s.arguments)
            .filter_map(|a| match a {
                Argument::Local(index) => Some(index + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        Self {
            steps,
            locals,
            balanced: missing == 0 && extra == 0,
        }
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// Adds the `try_end`s that are missing at the end of a block.
fn close_all(steps: &mut Vec<Step>) -> usize {
    let mut depth = 0usize;
    for step in steps.iter() {
        if opens(step.opcode) {
            depth += 1;
        } else if step.opcode == op::try_end {
            depth = depth.saturating_sub(1);
        }
    }
    for _ in 0..depth {
        steps.push(Step {
            opcode: op::try_end,
            negated: false,
            this_or_next: false,
            arguments: Box::default(),
            fail: STOP,
            end: STOP,
            open: STOP,
        });
    }
    depth
}

/// Fills in the jumps, from the last step to the first. Returns the number of
/// `try_end`s that close nothing.
fn link(steps: &mut [Step]) -> usize {
    /// The innermost block at this point: its end, and where a failure goes.
    struct Open {
        end: usize,
        fail: usize,
    }
    let mut blocks: Vec<Open> = Vec::new();
    for at in (0..steps.len()).rev() {
        let opcode = steps[at].opcode;
        if opcode == op::try_end {
            steps[at].end = at;
            blocks.push(Open { end: at, fail: at });
        } else if opens(opcode) {
            let end = blocks.pop().map_or(STOP, |b| b.end);
            steps[at].end = end;
            if let Some(step) = steps.get_mut(end) {
                step.open = at;
            }
        } else if let Some(block) = blocks.last_mut() {
            steps[at].end = block.end;
            steps[at].fail = block.fail;
            if opcode == op::else_try {
                block.fail = at + 1;
            }
        }
    }
    blocks.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_positive_numbers_have_tags() {
        let constant = |tag, value| Argument::Constant { tag, value };
        assert_eq!(Argument::new(-1), constant(0, -1));
        assert_eq!(Argument::new(200), constant(0, 200));
        assert_eq!(Argument::new((5 << 56) | 7), constant(5, 7));
        assert_eq!(Argument::new((17 << 56) | 3), Argument::Local(3));
    }
}
