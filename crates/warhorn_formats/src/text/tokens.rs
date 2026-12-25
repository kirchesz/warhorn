use crate::{ParseError, Result};

/// A cursor over whitespace-separated tokens. Errors report the line.
pub struct Tokens<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Tokens<'a> {
    pub fn new(text: &'a str) -> Self {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        Self { text, pos: 0 }
    }

    pub fn error<T>(&self, message: impl Into<String>) -> Result<T> {
        let line = self.text[..self.pos].matches('\n').count() + 1;
        Err(ParseError {
            offset: self.pos,
            message: format!("line {line}: {}", message.into()),
        })
    }

    fn skip_space(&mut self) {
        let rest = &self.text[self.pos..];
        self.pos += rest.len() - rest.trim_start().len();
    }

    pub fn is_done(&mut self) -> bool {
        self.skip_space();
        self.pos == self.text.len()
    }

    pub fn word(&mut self) -> Result<&'a str> {
        self.skip_space();
        let rest = &self.text[self.pos..];
        let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if len == 0 {
            return self.error("unexpected end of file");
        }
        self.pos += len;
        Ok(&rest[..len])
    }

    pub fn string(&mut self) -> Result<String> {
        self.word().map(str::to_owned)
    }

    /// An integer. Values above the `i64` range, such as face keys, wrap.
    pub fn int(&mut self) -> Result<i64> {
        let word = self.word()?;
        match word.parse::<i128>() {
            Ok(value) if value >= i128::from(i64::MIN) && value <= i128::from(u64::MAX) => {
                Ok(value as i64)
            }
            _ => self.error(format!("expected an integer, found {word:?}")),
        }
    }

    pub fn float(&mut self) -> Result<f32> {
        let word = self.word()?;
        match word.parse() {
            Ok(value) => Ok(value),
            Err(_) => self.error(format!("expected a number, found {word:?}")),
        }
    }

    pub fn floats<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for value in &mut out {
            *value = self.float()?;
        }
        Ok(out)
    }

    pub fn ints<const N: usize>(&mut self) -> Result<[i64; N]> {
        let mut out = [0; N];
        for value in &mut out {
            *value = self.int()?;
        }
        Ok(out)
    }

    /// A count that fits in what is left of the file.
    pub fn count(&mut self) -> Result<usize> {
        let value = self.int()?;
        match usize::try_from(value) {
            Ok(n) if n <= self.text.len() - self.pos => Ok(n),
            _ => self.error(format!("{value} is not a plausible count")),
        }
    }

    pub fn list<T>(
        &mut self,
        count: usize,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut out = Vec::with_capacity(count.min(1 << 16));
        for _ in 0..count {
            out.push(item(self)?);
        }
        Ok(out)
    }

    /// A count followed by that many items.
    pub fn counted<T>(&mut self, item: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let count = self.count()?;
        self.list(count, item)
    }

    /// Checks for `name version N`.
    pub fn header(&mut self, name: &str) -> Result<i64> {
        let found = self.word()?;
        if found != name {
            return self.error(format!("expected {name:?}, found {found:?}"));
        }
        if self.word()? != "version" {
            return self.error("expected \"version\"");
        }
        self.int()
    }

    pub fn finish(&mut self) -> Result<()> {
        if self.is_done() {
            Ok(())
        } else {
            self.error("unexpected data after the end")
        }
    }
}
