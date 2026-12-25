//! Lines of text in the bitmap font of the game.

use warhorn_data::Font;
use warhorn_world::links::{carry_over, is_mark};

/// How large text of the scale 1 is.
const LINE: f32 = 0.027;
/// From one line to the next one. Measured in the original.
const STEP: f32 = 0.0226;
/// Text of the size 1 in `game_variables.txt` is this much larger than its
/// font, which was measured too.
const ENLARGED: f32 = 1.075;

/// The scale of text whose size is given as in `game_variables.txt`.
pub fn scale(size: f32) -> f32 {
    size * ENLARGED / LINE
}

/// Screen units in one pixel of the font, for text of a given scale.
pub fn unit(font: &Font, scale: f32) -> f32 {
    LINE * scale / font.size
}

pub fn line_height(scale: f32) -> f32 {
    STEP * scale
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub fn width(font: &Font, text: &str, scale: f32) -> f32 {
    let seen = text.chars().filter(|c| !is_mark(*c));
    let pixels: f32 = seen.map(|c| font.glyph(c).postshift).sum();
    pixels * unit(font, scale)
}

/// Breaks text into lines no wider than `limit`. `^` and new lines end a line.
/// A word that is wider than the limit stays on a line of its own. Links go on
/// from line to line.
pub fn wrap(font: &Font, text: &str, scale: f32, limit: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split(['^', '\n']) {
        let mut line = String::new();
        for word in paragraph.split(' ').filter(|w| !w.is_empty()) {
            if line.is_empty() {
                line.push_str(word);
                continue;
            }
            let joined = format!("{line} {word}");
            if width(font, &joined, scale) > limit {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            } else {
                line = joined;
            }
        }
        lines.push(line);
    }
    carry_over(&mut lines);
    lines
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A font whose every character is ten pixels wide.
    pub(crate) fn font() -> Font {
        let characters: String = (32..127)
            .map(|code| {
                format!("<character code=\"{code}\" u=\"0\" v=\"0\" w=\"10\" h=\"20\" yadjust=\"16\" postshift=\"10\"/>")
            })
            .collect();
        Font::parse(&format!(
            "<FontData width=\"64\" height=\"64\" font_size=\"20\">{characters}</FontData>"
        ))
        .unwrap()
    }

    #[test]
    fn wraps_words_and_paragraphs() {
        let font = font();
        let ten = width(&font, "0123456789", 1.0);
        assert_eq!(
            wrap(&font, "one two three^^four", 1.0, ten),
            ["one two", "three", "", "four"]
        );
        assert_eq!(
            wrap(&font, "incomprehensible a", 1.0, ten),
            ["incomprehensible", "a"]
        );
    }
}
