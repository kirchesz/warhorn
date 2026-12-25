//! Positions: a place, a rotation and a scale, in Warband axes.

use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    /// The side, forward and up directions.
    pub axes: [[f32; 3]; 3],
    /// Meters, or map units on the world map.
    pub origin: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Position {
    fn default() -> Self {
        Self {
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

impl Hash for Position {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let numbers = self.axes.iter().flatten().chain(&self.origin);
        for number in numbers.chain(&self.scale) {
            number.to_bits().hash(state);
        }
    }
}

fn add(a: [f32; 3], b: [f32; 3], factor: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + b[i] * factor)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        a[j] * b[k] - a[k] * b[j]
    })
}

fn unit(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length > 1e-6 {
        v.map(|x| x / length)
    } else {
        fallback
    }
}

impl Position {
    pub fn at(x: f32, y: f32) -> Self {
        Self {
            origin: [x, y, 0.0],
            ..Self::default()
        }
    }

    /// Moves along one of the position's own axes.
    pub fn shift(&mut self, axis: usize, distance: f32) {
        self.origin = add(self.origin, self.axes[axis], distance);
    }

    /// Turns around one of the position's own axes, counterclockwise.
    pub fn rotate(&mut self, axis: usize, degrees: f32) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (first, second) = ((axis + 1) % 3, (axis + 2) % 3);
        let (a, b) = (self.axes[first], self.axes[second]);
        self.axes[first] = std::array::from_fn(|i| a[i] * cos + b[i] * sin);
        self.axes[second] = std::array::from_fn(|i| b[i] * cos - a[i] * sin);
    }

    /// Turns around the vertical, wherever the position's own up points.
    pub fn rotate_upright(&mut self, degrees: f32) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        for [x, y, _] in &mut self.axes {
            (*x, *y) = (*x * cos - *y * sin, *x * sin + *y * cos);
        }
    }

    /// Where `inner`, given relative to this position, really is.
    pub fn to_parent(self, inner: Self) -> Self {
        let turn = |v: [f32; 3]| {
            let [s, f, u] = self.axes;
            std::array::from_fn(|i| s[i] * v[0] + f[i] * v[1] + u[i] * v[2])
        };
        Self {
            axes: inner.axes.map(turn),
            origin: add(turn(inner.origin), self.origin, 1.0),
            scale: inner.scale,
        }
    }

    /// `other` as seen from this position.
    pub fn to_local(self, other: Self) -> Self {
        let turn = |v: [f32; 3]| self.axes.map(|axis| dot(axis, v));
        Self {
            axes: other.axes.map(turn),
            origin: turn(add(other.origin, self.origin, -1.0)),
            scale: other.scale,
        }
    }

    /// Goes from this position (0) to another one (1).
    pub fn mix(&self, to: &Self, amount: f32) -> Self {
        let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * amount);
        // Mixed axes are neither of unit length nor at right angles.
        let forward = unit(mix(self.axes[1], to.axes[1]), self.axes[1]);
        let up = mix(self.axes[2], to.axes[2]);
        let up = unit(add(up, forward, -dot(up, forward)), self.axes[2]);
        let side = cross(forward, up);
        // Keep a mirrored position mirrored.
        let mirrored = dot(cross(self.axes[1], self.axes[2]), self.axes[0]) < 0.0;
        Self {
            axes: [if mirrored { side.map(|v| -v) } else { side }, forward, up],
            origin: mix(self.origin, to.origin),
            scale: mix(self.scale, to.scale),
        }
    }

    pub fn distance(&self, other: &Self) -> f32 {
        let between = add(self.origin, other.origin, -1.0);
        dot(between, between).sqrt()
    }

    /// The angle around an axis, in degrees.
    pub fn angle(&self, axis: usize) -> f32 {
        let [side, forward, up] = self.axes;
        match axis {
            0 => forward[2].atan2(up[2]),
            1 => (-side[2]).atan2(up[2]),
            _ => (-forward[0]).atan2(forward[1]),
        }
        .to_degrees()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn turning_left_makes_forward_point_west() {
        let mut p = Position::default();
        p.rotate(2, 90.0);
        p.shift(1, 2.0);
        assert!(close(p.origin, [-2.0, 0.0, 0.0]));
        assert!((p.angle(2) - 90.0).abs() < 1e-4);
    }

    #[test]
    fn angles_come_back() {
        for axis in 0..3 {
            let mut p = Position::default();
            p.rotate(axis, 30.0);
            assert!((p.angle(axis) - 30.0).abs() < 1e-4, "axis {axis}");
        }
    }

    #[test]
    fn mixing_turns_and_moves() {
        let from = Position::default();
        let mut to = Position::at(4.0, 0.0);
        to.rotate(2, 90.0);
        let half = from.mix(&to, 0.5);
        assert!(close(half.origin, [2.0, 0.0, 0.0]));
        assert!((half.angle(2) - 45.0).abs() < 1e-3);
        assert!((dot(half.axes[0], half.axes[0]) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn local_and_parent_undo_each_other() {
        let mut parent = Position::at(3.0, -2.0);
        parent.rotate(2, 40.0);
        parent.rotate(0, 25.0);
        let mut inner = Position::at(1.0, 5.0);
        inner.rotate(1, 10.0);
        let back = parent.to_local(parent.to_parent(inner));
        assert!(close(back.origin, inner.origin));
        assert!(back.axes.iter().zip(inner.axes).all(|(a, b)| close(*a, b)));
    }
}
