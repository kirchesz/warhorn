//! Finds who is near a place without asking everyone. In a battle of thousands
//! all minds and blows need that, many times per second.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};

/// Meters of a cell, unless the battle is spread too far.
const CELL: f32 = 4.0;
/// Cells along each side, at most.
const MOST: usize = 192;

/// Fighters sorted by the square of the land on which they stand.
#[derive(Debug, Clone, Default)]
pub struct Grid {
    low: Vec2,
    cell: f32,
    columns: usize,
    rows: usize,
    /// Where the members of each cell begin, row by row, and the end.
    starts: Vec<u32>,
    members: Vec<u32>,
}

impl Grid {
    pub fn new(places: &[(usize, Vec3)]) -> Self {
        let known = || places.iter().filter(|(_, p)| p.is_finite());
        let low = known().fold(Vec2::MAX, |low, (_, p)| low.min(p.xz()));
        let high = known().fold(Vec2::MIN, |high, (_, p)| high.max(p.xz()));
        if low.x > high.x {
            return Self::default();
        }
        let size = high - low;
        let cell = CELL.max(size.max_element() / (MOST - 1) as f32);
        let count = |length: f32| ((length / cell) as usize + 1).min(MOST);
        let mut grid = Self {
            low,
            cell,
            columns: count(size.x),
            rows: count(size.y),
            starts: Vec::new(),
            members: Vec::new(),
        };
        let mut starts = vec![0_u32; grid.columns * grid.rows + 1];
        for (_, place) in known() {
            starts[grid.index(*place) + 1] += 1;
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        grid.members = vec![0; starts[starts.len() - 1] as usize];
        for (number, place) in known() {
            let slot = &mut next[grid.index(*place)];
            grid.members[*slot as usize] = *number as u32;
            *slot += 1;
        }
        grid.starts = starts;
        grid
    }

    fn index(&self, place: Vec3) -> usize {
        let at = (place.xz() - self.low) / self.cell;
        let (column, row) = (at.x as usize, at.y as usize);
        row.min(self.rows - 1) * self.columns + column.min(self.columns - 1)
    }

    /// Everyone within a distance, seen from above, and some who are a little
    /// farther away.
    pub fn near(&self, at: Vec3, radius: f32) -> impl Iterator<Item = usize> + '_ {
        let from = (at.xz() - radius - self.low) / self.cell.max(CELL);
        let to = (at.xz() + radius - self.low) / self.cell.max(CELL);
        let is_in = to.x >= 0.0 && to.y >= 0.0 && !self.starts.is_empty();
        // Numbers below zero become zero.
        let columns = from.x as usize..=(to.x as usize).min(self.columns.saturating_sub(1));
        let rows = from.y as usize..(to.y as usize + 1).min(self.rows);
        let is_in = is_in && columns.start() <= columns.end();
        rows.filter(move |_| is_in).flat_map(move |row| {
            let first = row * self.columns;
            let begin = self.starts[first + columns.start()] as usize;
            let end = self.starts[first + columns.end() + 1] as usize;
            self.members[begin..end].iter().map(|m| *m as usize)
        })
    }

    /// A distance within which everyone is, from wherever one of them stands.
    pub fn width(&self) -> f32 {
        (self.columns + self.rows) as f32 * self.cell
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_script::Random;

    #[test]
    fn it_misses_nobody() {
        let mut random = Random::new(3);
        for spread in [1.0, 40.0, 3000.0] {
            let mut place = || {
                let [x, y, z] = [(); 3].map(|()| random.unit() - 0.5);
                Vec3::new(x * spread, y * 5.0, z * spread * 0.3)
            };
            let places: Vec<(usize, Vec3)> = (0..500).map(|i| (i * 2, place())).collect();
            let grid = Grid::new(&places);
            for radius in [0.0, 1.5, 10.0, grid.width()] {
                let at = place() * 1.2;
                let mut found: Vec<usize> = grid.near(at, radius).collect();
                found.sort_unstable();
                let mut once = found.clone();
                once.dedup();
                assert_eq!(found, once);
                for (number, p) in &places {
                    let is_near = p.xz().distance(at.xz()) <= radius;
                    assert!(
                        !is_near || found.contains(number),
                        "{p} from {at}, {radius}"
                    );
                }
            }
            assert_eq!(grid.near(places[7].1, grid.width()).count(), 500);
        }
        assert_eq!(Grid::new(&[]).near(Vec3::ZERO, 100.0).count(), 0);
        assert_eq!(
            Grid::new(&[(1, Vec3::NAN)]).near(Vec3::ZERO, 9.0).count(),
            0
        );
    }
}
