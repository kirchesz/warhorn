/// The random numbers of the original: the generator of the Microsoft C
/// runtime. The number and order of draws decide what a scene looks like.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// 0 to 32767.
    pub fn draw(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16) & 0x7fff
    }

    /// 0 up to, but not including, 1.
    pub fn unit(&mut self) -> f32 {
        (self.draw() % 15817) as f32 / 15817.0
    }

    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        self.unit() * (high - low) + low
    }

    /// 0 up to, but not including, `limit`. Draws nothing if there is only one
    /// possible result.
    pub fn below(&mut self, limit: u32) -> u32 {
        if limit <= 1 { 0 } else { self.draw() % limit }
    }

    /// The mean of four draws, so mostly near one half.
    pub fn centered(&mut self) -> f32 {
        let sum = self.unit() + self.unit() + self.unit() + self.unit();
        sum / 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_c_runtime() {
        let mut random = Random::new(1);
        let draws: Vec<u32> = (0..5).map(|_| random.draw()).collect();
        assert_eq!(draws, [41, 18467, 6334, 26500, 19169]);
    }
}
