use super::Tokens;
use crate::Result;

const NOT: i64 = 0x8000_0000;
const THIS_OR_NEXT: i64 = 0x4000_0000;
/// No operation takes more arguments than this.
const MAX_ARGUMENTS: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub opcode: u32,
    pub negated: bool,
    pub this_or_next: bool,
    pub arguments: Vec<i64>,
}

pub type Block = Vec<Operation>;

pub(super) fn block(t: &mut Tokens) -> Result<Block> {
    t.counted(|t| {
        let code = t.int()?;
        let count = t.count()?;
        if count > MAX_ARGUMENTS {
            return t.error(format!("{count} arguments are too many"));
        }
        Ok(Operation {
            opcode: (code & !(NOT | THIS_OR_NEXT)) as u32,
            negated: code & NOT != 0,
            this_or_next: code & THIS_OR_NEXT != 0,
            arguments: t.list(count, Tokens::int)?,
        })
    })
}

/// A block that runs on an event or at an interval.
#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    /// Negative values name events; positive ones are intervals.
    pub interval: f32,
    pub operations: Block,
}

pub(super) fn triggers(t: &mut Tokens) -> Result<Vec<Trigger>> {
    t.counted(|t| {
        Ok(Trigger {
            interval: t.float()?,
            operations: block(t)?,
        })
    })
}
