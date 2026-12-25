//! Names in texts that lead to a page of the notes. The name stands between
//! marks from a private part of Unicode, which nobody writes: the first says
//! where it leads, and they are not seen.

use warhorn_script::Kind;

/// The page that a name leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    Note(Kind, i64),
    /// A page about the game itself.
    Info(i64),
}

/// The first mark says the kind of the page, others are the digits of its
/// number, and the last one stands after the name.
const FIRST: u32 = 0xf_0000;
const INFO: u32 = FIRST + 0xff;
const DIGIT: u32 = 0xf_0100;
const LAST: char = '\u{f0200}';

fn is_first(c: char) -> bool {
    (FIRST..=INFO).contains(&u32::from(c))
}

/// Whether a character is a part of a mark, which takes no place.
pub fn is_mark(c: char) -> bool {
    u32::from(c) >= FIRST
}

/// A name that leads to a page.
pub fn link(goal: Goal, name: &str) -> String {
    let (kind, id) = match goal {
        Goal::Note(kind, id) => (FIRST + kind as u32, id),
        Goal::Info(id) => (INFO, id),
    };
    let digits = (id.max(0).to_string().into_bytes().into_iter())
        .map(|d| char::from_u32(DIGIT + u32::from(d - b'0')).unwrap_or(LAST));
    let first = char::from_u32(kind).unwrap_or(LAST);
    let mut out = String::from(first);
    out.extend(digits);
    out.push_str(name);
    out.push(LAST);
    out
}

/// The words without the marks.
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| !is_mark(*c)).collect()
}

/// The mark of a link that has begun in a line and does not end there.
fn unfinished(line: &str) -> Option<&str> {
    let from = line.rfind(is_first)?;
    let rest = &line[from..];
    let name = rest.find(|c| !is_mark(c)).unwrap_or(rest.len());
    (!rest.contains(LAST)).then(|| &rest[..name])
}

/// Makes a link that goes over the end of a line go on in the next one.
pub fn carry_over(lines: &mut [String]) {
    for at in 1..lines.len() {
        if let Some(mark) = unfinished(&lines[at - 1]).map(str::to_owned) {
            lines[at - 1].push(LAST);
            lines[at].insert_str(0, &mark);
        }
    }
}

/// The parts of a line, and where each of them leads.
pub fn parts(line: &str) -> Vec<(String, Option<Goal>)> {
    let mut out: Vec<(String, Option<Goal>)> = Vec::new();
    let mut goal = None;
    let mut fresh = true;
    for c in line.chars() {
        let code = u32::from(c);
        if is_first(c) {
            goal = Some(if code == INFO {
                Goal::Info(0)
            } else {
                let kind = Kind::ALL.get((code - FIRST) as usize);
                Goal::Note(kind.copied().unwrap_or(Kind::Troop), 0)
            });
            fresh = true;
        } else if c == LAST {
            goal = None;
            fresh = true;
        } else if is_mark(c) {
            if let Some(Goal::Note(_, id) | Goal::Info(id)) = &mut goal {
                let digit = i64::from(code.saturating_sub(DIGIT).min(9));
                *id = id.saturating_mul(10).saturating_add(digit);
            }
        } else {
            if fresh {
                out.push((String::new(), goal));
                fresh = false;
            }
            if let Some((text, _)) = out.last_mut() {
                text.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lead_to_pages() {
        let khan = Goal::Note(Kind::Troop, 407);
        let text = format!(
            "{} rules, see {}.",
            link(khan, "Sanjar Khan"),
            link(Goal::Info(3), "Fiefs")
        );
        assert_eq!(plain(&text), "Sanjar Khan rules, see Fiefs.");
        let part = |text: &str, goal| (text.to_owned(), goal);
        assert_eq!(
            parts(&text),
            [
                part("Sanjar Khan", Some(khan)),
                part(" rules, see ", None),
                part("Fiefs", Some(Goal::Info(3))),
                part(".", None),
            ]
        );
    }

    #[test]
    fn links_go_on_in_the_next_line() {
        let town = Goal::Note(Kind::Party, 12);
        let text = link(town, "Old Praven");
        let (first, second) = text.split_once(' ').unwrap();
        let mut lines = [first.to_owned(), second.to_owned(), "end".to_owned()];
        carry_over(&mut lines);
        assert_eq!(parts(&lines[0]), [("Old".to_owned(), Some(town))]);
        assert_eq!(parts(&lines[1]), [("Praven".to_owned(), Some(town))]);
        assert_eq!(parts(&lines[2]), [("end".to_owned(), None)]);
    }
}
