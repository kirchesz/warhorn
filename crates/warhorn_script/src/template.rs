//! Fills in the braces of game text: `{s5}`, `{reg5}`, `{reg5?one:many}`,
//! `{playername}` and `{sir/madam}`.

use crate::{Host, State};

pub fn expand(text: &str, state: &State, host: &impl Host) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let inside = &rest[start + 1..];
        let Some(end) = closing(inside) else {
            rest = &rest[start..];
            break;
        };
        match token(&inside[..end], state, host) {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[start..start + end + 2]),
        }
        rest = &inside[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The brace that closes the one before `text`.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' if depth == 0 => return Some(at),
            b'}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The first `wanted` that is not inside inner braces.
fn split(text: &str, wanted: u8) -> Option<(&str, &str)> {
    let mut depth = 0;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ if byte == wanted && depth == 0 => return Some((&text[..at], &text[at + 1..])),
            _ => {}
        }
    }
    None
}

fn register(name: &str, state: &State) -> Option<i64> {
    let index: usize = name.strip_prefix("reg")?.parse().ok()?;
    state.registers.get(index).copied()
}

fn token(token: &str, state: &State, host: &impl Host) -> Option<String> {
    // Marks text that must not be translated.
    if token == "!" {
        return Some(String::new());
    }
    if token == "playername" {
        return Some(host.player_name());
    }
    if let Some(value) = register(token, state) {
        return Some(value.to_string());
    }
    let string = token.strip_prefix('s').and_then(|n| n.parse().ok());
    if let Some(string) = string.and_then(|n: usize| state.strings.get(n)) {
        return Some(string.clone());
    }
    if let Some((condition, choices)) = split(token, b'?') {
        let value = register(condition, state)?;
        let (yes, no) = split(choices, b':').unwrap_or((choices, ""));
        let choice = if value != 0 { yes } else { no };
        return Some(expand(choice, state, host));
    }
    let (man, woman) = split(token, b'/')?;
    let choice = if host.player_is_female() { woman } else { man };
    Some(expand(choice, state, host))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Nothing;

    #[test]
    fn fills_in_every_kind_of_brace() {
        let mut state = State::new(0, 1);
        state.registers[3] = 7;
        state.strings[1] = "a {s2}".into();
        let expand = |text| expand(text, &state, &Nothing);
        assert_eq!(expand("{!}{reg3} of {s1}"), "7 of a {s2}");
        assert_eq!(expand("{reg3?{reg3}:}.{reg4?yes:no}.{reg4?x}"), "7.no.");
        assert_eq!(expand("{Sir/Madam} {unknown} {open"), "Sir {unknown} {open");
    }
}
