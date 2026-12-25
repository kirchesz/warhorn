//! Measures how long the parts of a frame take, for the console. While nobody
//! asks, a measurement costs as much as reading one number.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

static ON: AtomicBool = AtomicBool::new(false);
static COSTS: Mutex<Costs> = Mutex::new(Costs {
    parts: BTreeMap::new(),
    begun: BTreeMap::new(),
});

/// The part of which there is one in every frame.
pub const FRAME: &str = "frame";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    pub sum: Duration,
    pub worst: Duration,
    pub count: u32,
}

struct Costs {
    parts: BTreeMap<&'static str, Cost>,
    /// Parts that begin in one system and end in another.
    begun: BTreeMap<&'static str, Instant>,
}

fn costs() -> MutexGuard<'static, Costs> {
    // Whoever panicked with it has left the numbers whole.
    COSTS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Costs {
    fn add(&mut self, name: &'static str, time: Duration) {
        let cost = self.parts.entry(name).or_default();
        cost.sum += time;
        cost.worst = cost.worst.max(time);
        cost.count += 1;
    }
}

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Starts or stops to measure. Starting forgets what was measured before.
pub fn turn(on: bool) {
    if on {
        let mut costs = costs();
        costs.parts.clear();
        costs.begun.clear();
    }
    ON.store(on, Ordering::Relaxed);
}

/// Everything measured so far, by name. Names go from the whole to the part:
/// `fight/minds` is a part of `fight`.
pub fn all() -> Vec<(&'static str, Cost)> {
    costs().parts.iter().map(|(n, c)| (*n, *c)).collect()
}

/// Measures until it is dropped.
#[must_use]
pub struct Span(Option<(&'static str, Instant)>);

pub fn span(name: &'static str) -> Span {
    Span(is_on().then(|| (name, Instant::now())))
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some((name, since)) = self.0.take() {
            costs().add(name, since.elapsed());
        }
    }
}

/// The beginning of a part that ends in another system.
pub fn begin(name: &'static str) {
    if is_on() {
        costs().begun.insert(name, Instant::now());
    }
}

pub fn end(name: &'static str) {
    if is_on() {
        let mut costs = costs();
        if let Some(since) = costs.begun.remove(name) {
            costs.add(name, since.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_counted_while_it_is_on() {
        drop(span("test/off"));
        turn(true);
        drop(span("test/one"));
        drop(span("test/one"));
        begin("test/two");
        end("test/two");
        end("test/never begun");
        turn(false);
        drop(span("test/one"));
        let count = |name| all().iter().find(|(n, _)| *n == name).map(|(_, c)| c.count);
        assert_eq!(count("test/one"), Some(2));
        assert_eq!(count("test/two"), Some(1));
        assert_eq!(count("test/off"), None);
        assert_eq!(count("test/never begun"), None);
    }
}
