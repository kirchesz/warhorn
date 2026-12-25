//! Where the parts of the windows are, as `game_variables.txt` of a module
//! says. The names of its values were matched with pictures of the original.

use std::collections::HashMap;

/// Text flags of the file.
const TOP: u32 = 0x1;
const RIGHT: u32 = 0x8;
const CENTER: u32 = 0x10;

/// The size of text that says nothing about it. Measured in the original.
const USUAL_TEXT: f32 = 0.024;

#[derive(Debug, Clone, Default)]
pub struct Markup(HashMap<String, f64>);

/// The place of a part and the look of its text.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spot {
    /// The lower left corner.
    pub at: [f32; 2],
    pub size: [f32; 2],
    /// The width and the height of the text.
    pub letters: [f32; 2],
    pub flags: u32,
    pub color: Option<[f32; 4]>,
    /// The color under the mouse.
    pub lit: Option<[f32; 4]>,
    /// The height of a button.
    pub height: f32,
}

impl Spot {
    pub fn is_centered(&self) -> bool {
        self.flags & CENTER != 0
    }

    pub fn is_right(&self) -> bool {
        self.flags & RIGHT != 0
    }

    /// Whether the text begins at the top of the box. Otherwise the first line
    /// stands on its lower edge.
    pub fn is_from_top(&self) -> bool {
        self.flags & TOP != 0
    }

    pub fn max(&self) -> [f32; 2] {
        [self.at[0] + self.size[0], self.at[1] + self.size[1]]
    }

    pub fn moved(mut self, by: [f32; 2]) -> Self {
        self.at = [self.at[0] + by[0], self.at[1] + by[1]];
        self
    }
}

fn color(bits: f64) -> [f32; 4] {
    let bits = bits as u32;
    let part = |shift: u32| ((bits >> shift) & 0xff) as f32 / 255.0;
    [part(16), part(8), part(0), 1.0]
}

impl Markup {
    /// Later values win.
    pub fn new(variables: &[(String, f64)]) -> Self {
        Self(variables.iter().cloned().collect())
    }

    pub fn find(&self, name: &str) -> Option<f32> {
        self.0.get(name).map(|v| *v as f32)
    }

    pub fn number(&self, name: &str, usual: f32) -> f32 {
        self.find(name).unwrap_or(usual)
    }

    pub fn color(&self, name: &str) -> Option<[f32; 4]> {
        self.0.get(name).map(|v| color(*v))
    }

    pub fn spot(&self, name: &str) -> Spot {
        let find = |end: &str| self.find(&format!("{name}_{end}"));
        let or = |end: &str, usual: f32| find(end).unwrap_or(usual);
        let flags = self.0.get(&format!("{name}_text_flags"));
        Spot {
            at: [or("position_x", 0.0), or("position_y", 0.0)],
            size: [or("size_x", 0.0), or("size_y", 0.0)],
            letters: [or("text_size_x", USUAL_TEXT), or("text_size_y", USUAL_TEXT)],
            flags: flags.map_or(0, |v| *v as u32),
            color: self.color(&format!("{name}_text_color")),
            lit: self.color(&format!("{name}_highlight_text_color")),
            height: or("h", 0.0),
        }
    }
}

/// Puts values into the places of a text such as `Level: %d`.
pub fn fill(text: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut values = values.iter();
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('%') {
            out.push('%');
            rest = after;
            continue;
        }
        let Some(end) = rest.find(|c: char| c.is_ascii_alphabetic()) else {
            break;
        };
        if let Some(value) = values.next() {
            let digits = rest[..end].split_once('.').map(|(_, d)| d.parse());
            match digits {
                Some(Ok(digits)) => out.push_str(&format!("{value:.digits$}")),
                _ => out.push_str(&value.to_string()),
            }
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_places_and_colors() {
        let values = [
            ("a_position_x", 0.5),
            ("a_text_color", f64::from(0xff00_3380_u32)),
            ("a_text_flags", 16.0),
            ("a_position_x", 0.25),
        ];
        let markup = Markup::new(&values.map(|(n, v)| (n.to_owned(), v)));
        let spot = markup.spot("a");
        assert_eq!(spot.at, [0.25, 0.0]);
        assert_eq!(spot.color, Some([0.0, 0.2, 128.0 / 255.0, 1.0]));
        assert!(spot.is_centered() && spot.lit.is_none());
        assert_eq!(spot.letters, [USUAL_TEXT; 2]);
    }

    #[test]
    fn fills_texts() {
        assert_eq!(fill("Level: %d", &[&7]), "Level: 7");
        assert_eq!(
            fill("%s (%d%% - Wounded)", &[&"Ymira", &8]),
            "Ymira (8% - Wounded)"
        );
        assert_eq!(fill("Speed = %2.1f", &[&6.04]), "Speed = 6.0");
        assert_eq!(fill("nothing", &[]), "nothing");
    }
}
