//! The gradient noise of the original. Its lookup tables belong to the game, so
//! they are read from the player's own executable and never stored here.

/// Later octaves shrink by this factor, whatever gain the caller asked for.
const LATER_GAIN: f32 = 0.61;

const PERMUTATION_BYTES: usize = 256;
const GRADIENT_BYTES: usize = 256 * 3 * 4;

#[derive(Clone)]
pub struct Noise {
    permutation: [u8; 256],
    gradients: Vec<[f32; 3]>,
}

impl Noise {
    /// Finds the tables in `mb_warband.exe`. They are recognized by shape: a
    /// shuffled list of all byte values, then 768 floats between -1 and 1.
    pub fn from_executable(data: &[u8]) -> Option<Self> {
        let total = PERMUTATION_BYTES + GRADIENT_BYTES;
        if data.len() < total {
            return None;
        }
        let mut counts = [0u32; 256];
        let mut distinct = 0;
        for (i, &byte) in data.iter().enumerate() {
            let count = &mut counts[byte as usize];
            *count += 1;
            distinct += usize::from(*count == 1);
            if i >= PERMUTATION_BYTES {
                let count = &mut counts[data[i - PERMUTATION_BYTES] as usize];
                *count -= 1;
                distinct -= usize::from(*count == 0);
            }
            if distinct == PERMUTATION_BYTES {
                let start = i + 1 - PERMUTATION_BYTES;
                if let Some(noise) = data.get(start..start + total).and_then(Self::from_table) {
                    return Some(noise);
                }
            }
        }
        None
    }

    fn from_table(data: &[u8]) -> Option<Self> {
        let (permutation, gradients) = data.split_at(PERMUTATION_BYTES);
        let permutation: [u8; 256] = permutation.try_into().ok()?;
        // Compilers also emit sorted lists of all byte values.
        let sorted = permutation.windows(2).filter(|w| w[0] < w[1]).count();
        if !(64..=192).contains(&sorted) {
            return None;
        }
        let floats: Vec<f32> = (gradients.as_chunks::<4>().0.iter())
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let plausible = |v: &f32| v.is_finite() && v.abs() <= 1.0;
        let small = floats.iter().filter(|v| v.abs() < 1e-4).count();
        if !floats.iter().all(plausible) || small > 64 {
            return None;
        }
        Some(Self {
            permutation,
            gradients: floats.as_chunks::<3>().0.to_vec(),
        })
    }

    /// Made-up tables, for tests that run without the game.
    pub fn synthetic(seed: u32) -> Self {
        let mut random = crate::random::Random::new(seed);
        let mut permutation = std::array::from_fn(|i| i as u8);
        for i in (1..256).rev() {
            permutation.swap(i, random.below(i as u32 + 1) as usize);
        }
        let gradients = (0..256)
            .map(|_| std::array::from_fn(|_| random.range(-0.6, 0.6)))
            .collect();
        Self {
            permutation,
            gradients,
        }
    }

    fn look_up(&self, index: i32) -> i32 {
        i32::from(self.permutation[(index & 255) as usize])
    }

    /// One octave. The result has one partial sum per gradient axis.
    fn octave(&self, wavelength: f32, point: [f32; 3]) -> [f32; 3] {
        if wavelength == 0.0 {
            return [0.0; 3];
        }
        let mut cell = [0i32; 3];
        // Per axis: offsets from, and weights of, the lower and upper planes.
        let mut offset = [[0.0f32; 2]; 3];
        let mut weight = [[0.0f32; 2]; 3];
        for axis in 0..3 {
            let q = (point[axis] + 1.0) / wavelength;
            let floor = q.floor();
            cell[axis] = floor as i32;
            let t = q - floor;
            let s = t - 1.0;
            offset[axis] = [t, s];
            weight[axis] = [
                (1.0 - 3.0 * (t * t)) + ((t * t) * 2.0) * t,
                (1.0 - 3.0 * (s * s)) - ((s * s) * 2.0) * s,
            ];
        }
        let mut sum = [0.0; 3];
        for e in 0..2 {
            let first = self.look_up(cell[0].wrapping_add(e as i32));
            for f in 0..2 {
                let second = self.look_up(cell[1].wrapping_add(first + f as i32));
                for g in 0..2 {
                    let third = self.look_up(cell[2].wrapping_add(second + g as i32));
                    let gradient = self.gradients[third as usize];
                    let w = (weight[0][e] * weight[1][f]) * weight[2][g];
                    for (axis, side) in [e, f, g].into_iter().enumerate() {
                        sum[axis] += (offset[axis][side] * w) * gradient[axis];
                    }
                }
            }
        }
        sum
    }

    /// Several octaves, each with a smaller amplitude and wavelength.
    pub fn sample(&self, wavelength: f32, gain: f32, octaves: u32, point: [f32; 3]) -> [f32; 3] {
        let mut sum = [0.0; 3];
        let mut norm = 0.0;
        let mut amplitude = 1.0f32;
        for octave in 0..octaves {
            let value = self.octave(amplitude * wavelength, point);
            for axis in 0..3 {
                sum[axis] += amplitude * value[axis];
            }
            norm += amplitude;
            amplitude *= if octave == 0 { gain } else { LATER_GAIN };
        }
        sum.map(|v| v / norm)
    }
}

/// The sum of the partial sums, which is ordinary gradient noise.
pub fn total([x, y, z]: [f32; 3]) -> f32 {
    x + y + z
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(noise: &Noise) -> Vec<u8> {
        let floats = noise.gradients.iter().flatten();
        let mut out = noise.permutation.to_vec();
        out.extend(floats.flat_map(|v| v.to_le_bytes()));
        out
    }

    #[test]
    fn tables_are_found_by_shape() {
        let noise = Noise::synthetic(1);
        let mut file: Vec<u8> = vec![0; 1000];
        // A decoy: byte values in order.
        file.extend(0..=255u8);
        file.extend(vec![7; 5000]);
        file.extend(bytes(&noise));
        file.extend([9; 40]);
        let found = Noise::from_executable(&file).unwrap();
        assert_eq!(found.permutation, noise.permutation);
        assert_eq!(found.gradients, noise.gradients);
        assert!(Noise::from_executable(&file[..6000]).is_none());
    }

    #[test]
    fn noise_is_continuous_and_vanishes_on_the_lattice() {
        let noise = Noise::synthetic(2);
        let at = |x: f32| total(noise.sample(10.0, 0.5, 1, [x, 9.0, 19.0]));
        // Positions are shifted by one, so 9 lies on a lattice point.
        assert!(at(9.0).abs() < 1e-5);
        assert!((at(-1.0001) - at(-0.9999)).abs() < 1e-3);
    }
}
