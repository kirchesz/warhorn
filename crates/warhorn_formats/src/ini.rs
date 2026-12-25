//! `module.ini`: `key = value` lines with `#` comments.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModuleIni {
    /// Keys are lower case. A key may repeat, and the order matters.
    pub entries: Vec<(String, String)>,
}

/// Where a resource listed in `module.ini` comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceDir {
    /// The game's `CommonRes` folder.
    Common,
    /// The module's `Resource` folder.
    Module,
}

impl ModuleIni {
    pub fn parse(text: &str) -> Self {
        let entries = text
            .lines()
            .filter_map(|line| {
                let line = line.split('#').next().unwrap_or_default();
                let (key, value) = line.split_once('=')?;
                Some((key.trim().to_ascii_lowercase(), value.trim().to_owned()))
            })
            .filter(|(key, _)| !key.is_empty())
            .collect();
        Self { entries }
    }

    /// The last value of a key.
    pub fn get(&self, key: &str) -> Option<&str> {
        (self.entries.iter().rev())
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// The number that a key has. A value that is not one counts as none.
    pub fn number(&self, key: &str) -> Option<f32> {
        let value: f32 = self.get(key)?.parse().ok()?;
        Some(value).filter(|v| v.is_finite())
    }

    /// Whether a switch is on: a number that is not zero.
    pub fn flag(&self, key: &str) -> Option<bool> {
        self.number(key).map(|v| v != 0.0)
    }

    /// BRF files to load, in order.
    pub fn resources(&self) -> Vec<(ResourceDir, &str)> {
        (self.entries.iter())
            .filter_map(|(key, value)| {
                let dir = match key.as_str() {
                    "load_resource" => ResourceDir::Common,
                    "load_mod_resource" | "load_module_resource" => ResourceDir::Module,
                    _ => return None,
                };
                Some((dir, value.as_str()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_switches_are_read() {
        let ini = ModuleIni::parse("a = 2.5\nb = 0\nc = 1\nd = much\ne = inf\n");
        assert_eq!(ini.number("a"), Some(2.5));
        assert_eq!([ini.flag("b"), ini.flag("c")], [Some(false), Some(true)]);
        let none = ["d", "e", "f"].map(|key| ini.number(key));
        assert_eq!(none, [None; 3]);
    }

    #[test]
    fn comments_and_order_are_handled() {
        let ini = ModuleIni::parse(
            "Module_Name = a # b\nload_resource = x\n#load_resource = no\nload_mod_resource=y\n",
        );
        assert_eq!(ini.get("module_name"), Some("a"));
        assert_eq!(
            ini.resources(),
            [(ResourceDir::Common, "x"), (ResourceDir::Module, "y")]
        );
    }
}
