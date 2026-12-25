//! The bitmap font of the interface: `font_data.xml` says where each character
//! is in the texture `font`.

use std::collections::HashMap;
use std::path::PathBuf;

use warhorn_vfs::GameDir;

use crate::{Error, Result};

/// One character, in pixels of the texture.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Glyph {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// How far right of the pen the picture starts.
    pub preshift: f32,
    /// How far above the baseline the picture starts.
    pub yadjust: f32,
    /// How far the pen moves.
    pub postshift: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Font {
    pub width: f32,
    pub height: f32,
    /// The size the characters were drawn at.
    pub size: f32,
    glyphs: HashMap<char, Glyph>,
}

impl Font {
    /// The font of a module, or else the one of the game.
    pub fn load(game: &GameDir, module: &str) -> Result<Self> {
        let own = PathBuf::from("Modules").join(module);
        let own = own.join("Data").join("font_data.xml");
        let (path, data) = match game.read(&own) {
            Ok(data) => (own, data),
            Err(_) => {
                let shared = PathBuf::from("Data").join("font_data.xml");
                let data = game.read(&shared)?;
                (shared, data)
            }
        };
        Self::parse(&String::from_utf8_lossy(&data)).map_err(|message| Error::Parse {
            file: path.display().to_string(),
            message,
        })
    }

    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let document = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
        let root = document.root_element();
        let number = |node: roxmltree::Node, name: &str| -> f32 {
            node.attribute(name)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0)
        };
        let mut glyphs = HashMap::new();
        for node in root.descendants().filter(|n| n.has_tag_name("character")) {
            let code = node.attribute("code").and_then(|c| c.parse::<u32>().ok());
            let Some(character) = code.and_then(char::from_u32) else {
                return Err("a character without a code".to_owned());
            };
            glyphs.insert(
                character,
                Glyph {
                    left: number(node, "u"),
                    top: number(node, "v"),
                    right: number(node, "w"),
                    bottom: number(node, "h"),
                    preshift: number(node, "preshift"),
                    yadjust: number(node, "yadjust"),
                    postshift: number(node, "postshift"),
                },
            );
        }
        let font = Self {
            width: number(root, "width"),
            height: number(root, "height"),
            size: number(root, "font_size"),
            glyphs,
        };
        if font.width <= 0.0 || font.height <= 0.0 || font.size <= 0.0 {
            return Err("the font has no size".to_owned());
        }
        Ok(font)
    }

    /// The character, or a question mark for one the font does not have.
    pub fn glyph(&self, character: char) -> Glyph {
        (self.glyphs.get(&character))
            .or_else(|| self.glyphs.get(&'?'))
            .copied()
            .unwrap_or_default()
    }

    pub fn has(&self, character: char) -> bool {
        self.glyphs.contains_key(&character)
    }

    pub fn len(&self) -> usize {
        self.glyphs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_characters() {
        let font = Font::parse(
            r#"<FontData width="64" height="32" font_size="20"><FontDetails>
            <character code="63" u="1" v="2" w="11" h="22" yadjust="18" postshift="9"/>
            </FontDetails></FontData>"#,
        )
        .unwrap();
        assert_eq!(font.len(), 1);
        assert_eq!(font.glyph('я').right, 11.0);
        assert!(!font.has('я'));
        assert!(Font::parse("<FontData/>").is_err());
    }
}
