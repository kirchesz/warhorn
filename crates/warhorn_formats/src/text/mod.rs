//! The text files of a module: whitespace-separated numbers and names, written
//! by the Module System. Inside names and texts `_` stands for a space.

mod records;
mod script;
mod tokens;

pub use records::*;
pub use script::{Block, Operation, Trigger};
pub use tokens::Tokens;

/// Turns an encoded text into a readable one.
pub fn decode(text: &str) -> String {
    text.replace('_', " ")
}
