//! Writes the state of a campaign as bytes and reads it back. Numbers have a
//! variable length, because most of them are small. The format has no names:
//! whoever writes a file also writes its version.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::position::Position;
use crate::state::{Kind, Random, Slots, State};

/// Why bytes cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Damaged(pub &'static str);

impl fmt::Display for Damaged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the data is damaged: {}", self.0)
    }
}

impl std::error::Error for Damaged {}

/// Bytes that are being read.
pub struct Reader<'a>(pub &'a [u8]);

impl Reader<'_> {
    fn bytes(&mut self, count: usize) -> Result<&[u8], Damaged> {
        let (head, rest) = (self.0.split_at_checked(count)).ok_or(Damaged("it ends too early"))?;
        self.0 = rest;
        Ok(head)
    }

    fn number(&mut self) -> Result<u64, Damaged> {
        let mut out = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.bytes(1)?[0];
            out |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(out);
            }
        }
        Err(Damaged("a number is too long"))
    }

    /// The length of a list. Every element takes at least one byte.
    fn length(&mut self) -> Result<usize, Damaged> {
        let length = self.number()?;
        usize::try_from(length)
            .ok()
            .filter(|l| *l <= self.0.len())
            .ok_or(Damaged("a list is longer than the data"))
    }
}

fn number(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Something that can be written and read again.
pub trait Store: Sized {
    fn store(&self, out: &mut Vec<u8>);
    fn restore(from: &mut Reader) -> Result<Self, Damaged>;
}

/// Implements [`Store`] for a struct from the list of all its fields.
#[macro_export]
macro_rules! stored {
    ($name:ty { $($field:ident),* $(,)? }) => {
        impl $crate::Store for $name {
            fn store(&self, out: &mut Vec<u8>) {
                // Fails to compile if a field is left out.
                let Self { $($field),* } = self;
                $($crate::Store::store($field, out);)*
            }

            fn restore(from: &mut $crate::Reader) -> Result<Self, $crate::Damaged> {
                $(let $field = $crate::Store::restore(from)?;)*
                Ok(Self { $($field),* })
            }
        }
    };
}

impl Store for u64 {
    fn store(&self, out: &mut Vec<u8>) {
        number(*self, out);
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        from.number()
    }
}

impl Store for i64 {
    fn store(&self, out: &mut Vec<u8>) {
        // Small negative numbers are small too.
        number((self << 1 ^ self >> 63) as u64, out);
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        let value = from.number()?;
        Ok((value >> 1) as i64 ^ -((value & 1) as i64))
    }
}

impl Store for bool {
    fn store(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        match from.bytes(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Damaged("a switch is neither on nor off")),
        }
    }
}

macro_rules! floats {
    ($($float:ty: $size:literal),*) => {$(
        impl Store for $float {
            fn store(&self, out: &mut Vec<u8>) {
                out.extend(self.to_le_bytes());
            }

            fn restore(from: &mut Reader) -> Result<Self, Damaged> {
                let mut bytes = [0; $size];
                bytes.copy_from_slice(from.bytes($size)?);
                Ok(Self::from_le_bytes(bytes))
            }
        }
    )*};
}
floats!(f32: 4, f64: 8);

impl Store for String {
    fn store(&self, out: &mut Vec<u8>) {
        number(self.len() as u64, out);
        out.extend(self.as_bytes());
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        let length = from.length()?;
        let bytes = from.bytes(length)?.to_vec();
        Self::from_utf8(bytes).map_err(|_| Damaged("text is not UTF-8"))
    }
}

impl<T: Store> Store for Option<T> {
    fn store(&self, out: &mut Vec<u8>) {
        self.is_some().store(out);
        if let Some(value) = self {
            value.store(out);
        }
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        Ok(if bool::restore(from)? {
            Some(T::restore(from)?)
        } else {
            None
        })
    }
}

impl<T: Store, const N: usize> Store for [T; N] {
    fn store(&self, out: &mut Vec<u8>) {
        self.iter().for_each(|v| v.store(out));
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        let values: Vec<T> = (0..N).map(|_| T::restore(from)).collect::<Result<_, _>>()?;
        values
            .try_into()
            .map_err(|_| Damaged("a list is too short"))
    }
}

macro_rules! tuples {
    ($(($($name:ident $at:tt),*))*) => {$(
        impl<$($name: Store),*> Store for ($($name,)*) {
            fn store(&self, out: &mut Vec<u8>) {
                $(self.$at.store(out);)*
            }

            fn restore(from: &mut Reader) -> Result<Self, Damaged> {
                Ok(($($name::restore(from)?,)*))
            }
        }
    )*};
}
tuples!((A 0, B 1) (A 0, B 1, C 2));

macro_rules! lists {
    ($($list:ident<$name:ident: $($bound:path),*>)*) => {$(
        impl<$name: $($bound +)*> Store for $list<$name> {
            fn store(&self, out: &mut Vec<u8>) {
                number(self.len() as u64, out);
                self.iter().for_each(|v| v.store(out));
            }

            fn restore(from: &mut Reader) -> Result<Self, Damaged> {
                let length = from.length()?;
                (0..length).map(|_| T::restore(from)).collect()
            }
        }
    )*};
}
lists!(Vec<T: Store> VecDeque<T: Store> BTreeSet<T: Store, Ord>);

impl<K: Store + Ord, V: Store> Store for BTreeMap<K, V> {
    fn store(&self, out: &mut Vec<u8>) {
        number(self.len() as u64, out);
        for (key, value) in self {
            key.store(out);
            value.store(out);
        }
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        let length = from.length()?;
        (0..length).map(|_| Store::restore(from)).collect()
    }
}
impl Store for Kind {
    fn store(&self, out: &mut Vec<u8>) {
        out.push(*self as u8);
    }

    fn restore(from: &mut Reader) -> Result<Self, Damaged> {
        let index = usize::from(from.bytes(1)?[0]);
        (Self::ALL.get(index).copied()).ok_or(Damaged("there is no such kind of record"))
    }
}

stored!(Position {
    axes,
    origin,
    scale
});

stored!(State {
    registers,
    strings,
    positions,
    globals,
    slots,
    multiplier,
    random,
    trigger,
    result,
    result_text,
});

macro_rules! wrappers {
    ($($name:ident),*) => {$(
        impl Store for $name {
            fn store(&self, out: &mut Vec<u8>) {
                self.0.store(out);
            }

            fn restore(from: &mut Reader) -> Result<Self, Damaged> {
                Store::restore(from).map(Self)
            }
        }
    )*};
}
wrappers!(Slots, Random);

#[cfg(test)]
mod tests {
    use super::*;

    fn again<T: Store>(value: &T) -> T {
        let mut out = Vec::new();
        value.store(&mut out);
        let mut reader = Reader(&out);
        let read = T::restore(&mut reader).unwrap();
        assert!(reader.0.is_empty(), "something is left");
        // Every shorter piece is an error and not a crash.
        for length in 0..out.len() {
            let _ = T::restore(&mut Reader(&out[..length]));
        }
        read
    }

    #[test]
    fn numbers_and_lists_come_back() {
        for value in [0, 1, -1, 63, 64, -65, i64::MAX, i64::MIN] {
            assert_eq!(again(&value), value);
        }
        let map: BTreeMap<(i64, i64), Vec<String>> =
            [((1, -2), vec!["a".to_owned(), "б".to_owned()])].into();
        assert_eq!(again(&map), map);
        assert_eq!(again(&[Some(1.5_f32), None]), [Some(1.5), None]);
    }

    #[test]
    fn a_state_comes_back() {
        let mut state = State::new(5, 7);
        state.globals[3] = -12;
        state.strings[1] = "word".to_owned();
        state.slots.set(Kind::Party, 40, 3, 9);
        state.random.draw();
        state.result = Some(4);
        assert_eq!(again(&state), state);
    }

    #[test]
    fn a_length_beyond_the_data_is_an_error() {
        let mut out = Vec::new();
        number(1 << 50, &mut out);
        assert!(Vec::<i64>::restore(&mut Reader(&out)).is_err());
    }
}
