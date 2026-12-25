use std::collections::BTreeMap;
use std::fmt;

/// Why an operation could not do its work. The script goes on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fault(pub String);

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for Fault {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for Fault {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// Calls of one operation that is not implemented.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unknown {
    pub calls: u64,
    /// Calls by script.
    pub scripts: BTreeMap<String, u64>,
}

/// What went wrong while scripts ran.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// Operations that were run, whether or not they are implemented.
    pub steps: u64,
    /// By opcode.
    pub unknown: BTreeMap<u32, Unknown>,
    /// Calls of operations that are only partly implemented, by opcode.
    pub partial: BTreeMap<u32, u64>,
    /// By opcode, script and message.
    pub faults: BTreeMap<(u32, String, Fault), u64>,
    /// Scripts that were stopped because they ran for too long.
    pub stopped: BTreeMap<String, u64>,
}

impl Report {
    pub(crate) fn unknown(&mut self, opcode: u32, script: &str) {
        let unknown = self.unknown.entry(opcode).or_default();
        unknown.calls += 1;
        match unknown.scripts.get_mut(script) {
            Some(calls) => *calls += 1,
            None => {
                unknown.scripts.insert(script.to_owned(), 1);
            }
        }
    }

    pub(crate) fn fault(&mut self, opcode: u32, script: &str, fault: Fault) {
        let key = (opcode, script.to_owned(), fault);
        *self.faults.entry(key).or_default() += 1;
    }
}
