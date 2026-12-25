//! Watches a machine while it runs: which scripts take the time, and with what
//! parameters some of them are called. It changes nothing that scripts can see.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

/// So many calls of watched scripts are kept.
const KEPT: usize = 200;

/// What a script has cost, without the scripts that it calls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    pub calls: u64,
    pub steps: u64,
    pub time: Duration,
}

#[derive(Debug, Clone, Default)]
pub struct Probe {
    /// By script or trigger.
    pub costs: BTreeMap<String, Cost>,
    /// Scripts whose calls are written down.
    pub watched: BTreeSet<String>,
    /// The last calls of those, the newest last.
    pub calls: VecDeque<String>,
    /// What the calls inside the running script have cost.
    inner: (u64, Duration),
}

impl Probe {
    /// Begins a script. Returns what [`Probe::end`] needs.
    pub(crate) fn begin(&mut self) -> (u64, Duration) {
        std::mem::take(&mut self.inner)
    }

    pub(crate) fn end(
        &mut self,
        name: &str,
        parameters: &[i64],
        success: bool,
        outer: (u64, Duration),
        whole: (u64, Duration),
    ) {
        let own = (
            whole.0.saturating_sub(self.inner.0),
            whole.1.saturating_sub(self.inner.1),
        );
        self.inner = (outer.0 + whole.0, outer.1 + whole.1);
        if !self.costs.contains_key(name) {
            self.costs.insert(name.to_owned(), Cost::default());
        }
        if let Some(cost) = self.costs.get_mut(name) {
            cost.calls += 1;
            cost.steps += own.0;
            cost.time += own.1;
        }
        if self.watched.contains(name) {
            if self.calls.len() >= KEPT {
                self.calls.pop_front();
            }
            let end = if success { "" } else { ", stopped early" };
            self.calls
                .push_back(format!("{name}{parameters:?}: {} steps{end}", whole.0));
        }
    }
}
