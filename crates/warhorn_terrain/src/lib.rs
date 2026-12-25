//! Outdoor terrain. A terrain code describes generated hills and rivers, and a
//! scene file stores corrections to them.

mod code;
mod flora;
mod ground;
mod noise;
mod random;
mod relief;
mod river;

pub use code::{Region, TerrainCode};
pub use flora::{Flora, Plant, grow};
pub use ground::{Ground, LAYERS};
pub use noise::{Noise, total};
pub use random::Random;
pub use relief::{Cover, Relief, generate};
