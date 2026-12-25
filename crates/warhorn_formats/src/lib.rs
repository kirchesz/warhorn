//! Parsers for Warband's binary formats.
//!
//! Every parser takes a byte slice, returns an error for anything it does not
//! understand, and never panics or allocates more than the input justifies.

pub mod brf;
pub mod dds;
pub mod ini;
mod reader;
pub mod sco;
pub mod text;
pub mod wav;

pub use reader::{ParseError, Result};

pub type Vec3 = [f32; 3];
