//! The code and text of a module, ready to run.

use std::collections::HashMap;
use std::sync::Arc;

use warhorn_formats::text::{Block, FullTrigger, Script, Trigger};

use crate::Code;

pub(crate) struct Delayed {
    pub check: f32,
    pub delay: f32,
    pub rearm: f32,
    pub conditions: Code,
    pub consequences: Code,
}

impl Delayed {
    pub fn new(trigger: &FullTrigger) -> Self {
        Self {
            check: trigger.check_interval,
            delay: trigger.delay_interval,
            rearm: trigger.rearm_interval,
            conditions: Code::new(&trigger.conditions),
            consequences: Code::new(&trigger.consequences),
        }
    }
}

#[derive(Default)]
pub struct Program {
    pub(crate) scripts: Vec<(String, Code)>,
    by_name: HashMap<String, usize>,
    pub(crate) simple_triggers: Vec<(f32, Code)>,
    pub(crate) triggers: Arc<Vec<Delayed>>,
    pub(crate) strings: Vec<String>,
    pub(crate) quick_strings: Vec<String>,
    globals: usize,
}

impl Program {
    /// `strings` and `quick_strings` are text as the player sees it.
    pub fn new(
        scripts: &[Script],
        strings: Vec<String>,
        quick_strings: Vec<String>,
        globals: usize,
    ) -> Self {
        let scripts: Vec<_> = scripts
            .iter()
            .map(|s| (s.name.clone(), Code::new(&s.operations)))
            .collect();
        let by_name = scripts
            .iter()
            .enumerate()
            .map(|(index, (name, _))| (name.clone(), index))
            .collect();
        Self {
            scripts,
            by_name,
            strings,
            quick_strings,
            globals,
            ..Self::default()
        }
    }

    pub fn with_triggers(mut self, simple: &[Trigger], full: &[FullTrigger]) -> Self {
        self.simple_triggers = simple
            .iter()
            .map(|t| (t.interval, Code::new(&t.operations)))
            .collect();
        self.triggers = Arc::new(full.iter().map(Delayed::new).collect());
        self
    }

    pub fn script(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub fn globals(&self) -> usize {
        self.globals
    }

    /// Scripts whose blocks do not close.
    pub fn unbalanced(&self) -> impl Iterator<Item = &str> {
        (self.scripts.iter())
            .filter(|(_, code)| !code.balanced)
            .map(|(name, _)| name.as_str())
    }
}

/// Counts how often each operation is written in some blocks.
pub fn blocks<'a>(
    blocks: impl IntoIterator<Item = &'a Block>,
) -> std::collections::BTreeMap<u32, u64> {
    let mut out = std::collections::BTreeMap::new();
    for operation in blocks.into_iter().flatten() {
        *out.entry(operation.opcode).or_default() += 1;
    }
    out
}
