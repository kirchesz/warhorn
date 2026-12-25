use std::fmt;

/// Longer names do not occur, so a larger length means a misread field.
const MAX_STRING: usize = 4096;

/// What went wrong and at which byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub offset: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at byte {:#x}: {}", self.offset, self.message)
    }
}

impl std::error::Error for ParseError {}

pub type Result<T> = std::result::Result<T, ParseError>;

/// A bounds-checked little-endian cursor.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub fn error<T>(&self, message: impl Into<String>) -> Result<T> {
        Err(ParseError {
            offset: self.pos,
            message: message.into(),
        })
    }

    pub fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        if len > self.remaining() {
            return self.error(format!(
                "unexpected end of file: {len} bytes needed, {} left",
                self.remaining()
            ));
        }
        let bytes = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(bytes)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        let bytes = self.bytes(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn i32(&mut self) -> Result<i32> {
        self.array().map(i32::from_le_bytes)
    }

    pub fn f32(&mut self) -> Result<f32> {
        self.array().map(f32::from_le_bytes)
    }

    pub fn floats<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for value in &mut out {
            *value = self.f32()?;
        }
        Ok(out)
    }

    pub fn string(&mut self) -> Result<String> {
        let start = self.pos;
        let len = self.u32()? as usize;
        if len > MAX_STRING {
            self.pos = start;
            return self.error(format!("string length {len} is not plausible"));
        }
        let bytes = self.bytes(len)?;
        Ok(match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            // Keep every byte distinguishable instead of replacing it.
            Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
        })
    }

    /// Reads a list: a `u32` count, then that many items.
    ///
    /// `min_size` is the smallest number of bytes one item can take. It stops
    /// a corrupted count from causing a huge allocation.
    pub fn list<T>(
        &mut self,
        min_size: usize,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        let start = self.pos;
        let count = self.u32()? as usize;
        if count > self.remaining() / min_size {
            self.pos = start;
            return self.error(format!("count {count} does not fit in the file"));
        }
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(item(self)?);
        }
        Ok(items)
    }

    /// Fails if anything is left to read.
    pub fn finish(&self) -> Result<()> {
        match self.remaining() {
            0 => Ok(()),
            left => self.error(format!("{left} unexpected bytes after the end")),
        }
    }
}
