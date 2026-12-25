//! The way of a party over the campaign map: a search over the triangles of
//! the map mesh, then a string pulled tight through the edges it crosses.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::map::{Map, Triangle, is_forest, is_land};

pub type Point = [f32; 2];

/// The land triangle behind each edge. Edge `i` goes from corner `i` to the
/// next one.
pub(crate) type Links = [Option<u32>; 3];

/// How far apart the places are that are looked at along a straight line.
const LINE_STEP: f32 = 0.2;
/// How much longer a way through a forest feels. An estimate, like the speed
/// in forests that it follows from.
const FOREST_COST: f32 = 1.4;

pub(crate) fn links(triangles: &[Triangle]) -> Vec<Links> {
    // Corners are compared by place, because a map may repeat vertices.
    let corner = |t: &Triangle, i: usize| t.corners[i % 3].map(f32::to_bits);
    let mut edges: HashMap<_, u32> = HashMap::new();
    let mut out = vec![[None; 3]; triangles.len()];
    for (index, triangle) in triangles.iter().enumerate() {
        if !is_land(triangle.terrain) {
            continue;
        }
        for side in 0..3 {
            let (a, b) = (corner(triangle, side), corner(triangle, side + 1));
            let Some(place) = edges.insert((a.min(b), a.max(b)), (index * 3 + side) as u32) else {
                continue;
            };
            let (other, other_side) = (place as usize / 3, place as usize % 3);
            out[index][side] = Some(other as u32);
            out[other][other_side] = Some(index as u32);
        }
    }
    out
}

pub fn distance(a: Point, b: Point) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

pub fn toward(from: Point, to: Point, amount: f32) -> Point {
    [0, 1].map(|i| from[i] + (to[i] - from[i]) * amount)
}

/// Twice the area of a triangle; positive if `c` is on the left of `a`-`b`.
fn turn(a: Point, b: Point, c: Point) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
}

/// Costs in a heap. They are never negative or NaN, so their bits are in order.
fn key(cost: f32) -> Reverse<u32> {
    Reverse(cost.to_bits())
}

/// How a triangle was reached: the length of the way, the point, and the
/// triangle before it with the side that was crossed.
type Reached = (f32, Point, Option<(usize, usize)>);

impl Map {
    pub fn is_land(&self, [x, y]: Point) -> bool {
        self.at(x, y).is_some_and(|(terrain, _)| is_land(terrain))
    }

    /// Whether a party can walk straight from one place to another.
    pub fn is_clear(&self, from: Point, to: Point) -> bool {
        let steps = (distance(from, to) / LINE_STEP).ceil().max(1.0) as usize;
        (1..=steps).all(|i| self.is_land(toward(from, to, i as f32 / steps as f32)))
    }

    /// The nearest place on land. Towns on the coast can lie in the water.
    fn foothold(&self, from: Point) -> Option<Point> {
        (0..40).find_map(|ring| {
            let radius = ring as f32 * 0.25;
            (0..16).find_map(|i| {
                let (sin, cos) = (i as f32 / 16.0 * std::f32::consts::TAU).sin_cos();
                let place = [from[0] + cos * radius, from[1] + sin * radius];
                self.is_land(place).then_some(place)
            })
        })
    }

    /// The places to walk through to get to `to`, which comes last. If there is
    /// no way, it leads as near as possible.
    pub fn way(&self, from: Point, to: Point) -> Vec<Point> {
        let direct = vec![to];
        if self.is_clear(from, to) {
            return direct;
        }
        let ends = (self.foothold(from), self.foothold(to));
        let (Some(start), Some(goal)) = ends else {
            return direct;
        };
        let triangle = |[x, y]: Point| self.find(x, y).map(|(index, _)| index);
        let (Some(first), Some(last)) = (triangle(start), triangle(goal)) else {
            return direct;
        };
        let (doors, reached) = self.corridor(first, last, start, goal);
        // Who stands on an edge has already passed it.
        let passed = |door: &&[Point; 2]| turn(door[0], door[1], start).abs() < 1e-4;
        let passed = doors.iter().take_while(passed).count();
        let mut way = pull(start, goal, &doors[passed..]);
        if reached {
            // The rest of the way to a town on the coast.
            if goal != to {
                way.push(to);
            }
        } else {
            way.pop();
            way.extend(doors.last().map(|[a, b]| toward(*a, *b, 0.5)));
        }
        way
    }

    /// The edges to cross, left end first, and whether they lead to `last`.
    fn corridor(
        &self,
        first: usize,
        last: usize,
        start: Point,
        goal: Point,
    ) -> (Vec<[Point; 2]>, bool) {
        // Cost so far, the place where the triangle was entered, and from where.
        let mut seen: HashMap<usize, Reached> = HashMap::new();
        let mut open = BinaryHeap::new();
        seen.insert(first, (0.0, start, None));
        open.push((key(distance(start, goal)), Reverse(first), key(0.0)));
        let mut nearest = (distance(start, goal), first);
        while let Some((_, Reverse(index), Reverse(cost))) = open.pop() {
            let (best, entered, _) = seen[&index];
            if best.to_bits() < cost {
                continue;
            }
            let left = distance(entered, goal);
            if left < nearest.0 {
                nearest = (left, index);
            }
            if index == last {
                nearest = (0.0, index);
                break;
            }
            let slow = if is_forest(self.triangles[index].terrain) {
                FOREST_COST
            } else {
                1.0
            };
            for side in 0..3 {
                let Some(next) = self.links[index][side].map(|n| n as usize) else {
                    continue;
                };
                let [a, b] = self.edge(index, side);
                let middle = toward(a, b, 0.5);
                let cost = best + distance(entered, middle) * slow;
                if seen.get(&next).is_none_or(|(known, _, _)| cost < *known) {
                    seen.insert(next, (cost, middle, Some((index, side))));
                    let estimate = cost + distance(middle, goal);
                    open.push((key(estimate), Reverse(next), key(cost)));
                }
            }
        }
        let mut doors = Vec::new();
        let mut at = nearest.1;
        while let Some((before, side)) = seen[&at].2 {
            doors.push(self.edge(before, side));
            at = before;
        }
        doors.reverse();
        (doors, nearest.1 == last)
    }

    /// The ends of an edge: the one on the left of who leaves through it first.
    fn edge(&self, triangle: usize, side: usize) -> [Point; 2] {
        let corners = self.triangles[triangle].corners.map(|[x, y, _]| [x, y]);
        let (a, b) = (corners[side], corners[(side + 1) % 3]);
        if turn(a, b, corners[(side + 2) % 3]) > 0.0 {
            [b, a]
        } else {
            [a, b]
        }
    }
}

/// The shortest line through a row of edges.
fn pull(start: Point, goal: Point, doors: &[[Point; 2]]) -> Vec<Point> {
    let mut out = Vec::new();
    let mut from = start;
    let [mut left, mut right] = [start; 2];
    let (mut left_at, mut right_at) = (0, 0);
    let mut at = 0;
    while at <= doors.len() {
        let [new_left, new_right] = doors.get(at).copied().unwrap_or([goal; 2]);
        if turn(from, right, new_right) >= 0.0 {
            if from == right || turn(from, left, new_right) < 0.0 {
                (right, right_at) = (new_right, at);
            } else {
                out.push(left);
                from = left;
                at = left_at + 1;
                right = from;
                right_at = left_at;
                continue;
            }
        }
        if turn(from, left, new_left) <= 0.0 {
            if from == left || turn(from, right, new_left) > 0.0 {
                (left, left_at) = (new_left, at);
            } else {
                out.push(right);
                from = right;
                at = right_at + 1;
                left = from;
                left_at = right_at;
                continue;
            }
        }
        at += 1;
    }
    out.push(goal);
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_formats::text::{MapFace, MapMesh};

    /// Squares of ten units; the terrain of each is given row by row.
    fn map(rows: &[&[i64]]) -> Map {
        let width = rows[0].len();
        let mut vertices = Vec::new();
        for y in 0..=rows.len() {
            for x in 0..=width {
                vertices.push([x as f32 * 10.0, y as f32 * 10.0, 0.0]);
            }
        }
        let mut faces = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            for (x, &terrain) in row.iter().enumerate() {
                let a = y * (width + 1) + x;
                let b = a + width + 1;
                for vertices in [vec![a, a + 1, b + 1], vec![a, b + 1, b]] {
                    faces.push(MapFace {
                        terrain,
                        unknown: 0,
                        vertices,
                    });
                }
            }
        }
        Map::new(Some(&MapMesh { vertices, faces }))
    }

    fn length(from: Point, way: &[Point]) -> f32 {
        let from = std::iter::once(&from).chain(way);
        from.zip(way).map(|(a, b)| distance(*a, *b)).sum()
    }

    #[test]
    fn walks_straight_where_nothing_is_in_the_way() {
        let map = map(&[&[3, 3, 3]]);
        assert_eq!(map.way([1.0, 1.0], [29.0, 9.0]), [[29.0, 9.0]]);
    }

    #[test]
    fn goes_around_water_along_its_corners() {
        let map = map(&[&[3, 0, 3], &[3, 0, 3], &[3, 3, 3]]);
        let (from, to) = ([5.0, 5.0], [25.0, 5.0]);
        let way = map.way(from, to);
        assert_eq!(way, [[10.0, 20.0], [20.0, 20.0], to]);
        assert!((length(from, &way) - (2.0 * 5.0f32.hypot(15.0) + 10.0)).abs() < 1e-3);
    }

    #[test]
    fn gets_as_near_as_possible() {
        let map = map(&[&[3, 0, 3]]);
        let end = *map.way([1.0, 1.0], [25.0, 5.0]).last().unwrap();
        assert!(end[0] <= 10.0, "{end:?}");
    }

    #[test]
    fn a_goal_in_the_water_is_reached_from_the_shore() {
        let map = map(&[&[3, 0, 3], &[3, 3, 3]]);
        let way = map.way([5.0, 5.0], [19.0, 5.0]);
        assert_eq!(way.last(), Some(&[19.0, 5.0]));
        assert!(way.len() > 2, "{way:?}");
    }
}
