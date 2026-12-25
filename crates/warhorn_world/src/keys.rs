//! The keys and the buttons of the mouse as scripts ask about them: by the
//! scan codes of the keyboard, with 224 to 231 for the mouse and 238 and 239
//! for the wheel. The strings of Diplomacy name these numbers. What is held is
//! input and not state: it is neither hashed nor saved.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The numbers of the mouse.
pub const LEFT_BUTTON: i64 = 224;
pub const RIGHT_BUTTON: i64 = 225;
pub const WHEEL_UP: i64 = 238;
pub const WHEEL_DOWN: i64 = 239;

/// The game key that shows the orders.
pub const VIEW_ORDERS: i64 = 22;

/// The keys of every game key of the modules, by its number, as the options of
/// the game show them. Keys cannot be changed there yet. Which number is what
/// follows from the scripts for 0, 1, 4, 6, 7, 19 and 22 to 28, as
/// `docs/specs/differences.md` says; the rest, and keys that the engine has no
/// use for, are estimates.
pub const GAME_KEYS: [&[i64]; 41] = [
    // Walking ahead, back, left and right.
    &[17],
    &[31],
    &[30],
    &[32],
    // The action, jumping, striking and blocking.
    &[33],
    &[57],
    &[LEFT_BUTTON],
    &[RIGHT_BUTTON],
    // Kicking and changing how a weapon is held.
    &[18],
    &[45],
    // The four items.
    &[],
    &[],
    &[],
    &[],
    // The next weapon and the next shield.
    &[WHEEL_UP],
    &[WHEEL_DOWN],
    // Dropping and sheathing.
    &[34],
    &[44],
    // Leaving, looking closer, seeing oneself, the eyes and the orders.
    &[15],
    &[42],
    &[47],
    &[19],
    &[14],
    // The six orders.
    &[59],
    &[60],
    &[61],
    &[62],
    &[63],
    &[64],
    // Everyone and the nine groups.
    &[11],
    &[2],
    &[3],
    &[4],
    &[5],
    &[6],
    &[7],
    &[8],
    &[9],
    &[10],
    // The groups in the other order, and everyone near.
    &[41],
    &[39],
];

/// The name of a key, as far as the engine knows it.
pub fn name(code: i64) -> &'static str {
    const LETTERS: [(i64, &str); 26] = [
        (30, "A"),
        (48, "B"),
        (46, "C"),
        (32, "D"),
        (18, "E"),
        (33, "F"),
        (34, "G"),
        (35, "H"),
        (23, "I"),
        (36, "J"),
        (37, "K"),
        (38, "L"),
        (50, "M"),
        (49, "N"),
        (24, "O"),
        (25, "P"),
        (16, "Q"),
        (19, "R"),
        (31, "S"),
        (20, "T"),
        (22, "U"),
        (47, "V"),
        (17, "W"),
        (45, "X"),
        (21, "Y"),
        (44, "Z"),
    ];
    const NUMBERED: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    const FUNCTIONS: [&str; 10] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"];
    if let Some((_, letter)) = LETTERS.iter().find(|(c, _)| *c == code) {
        return letter;
    }
    match code {
        1 => "Escape",
        2..=11 => NUMBERED[(code - 2) as usize],
        12 => "-",
        13 => "=",
        14 => "Backspace",
        15 => "Tab",
        28 => "Enter",
        29 => "Left Control",
        39 => ";",
        41 => "~",
        42 => "Left Shift",
        54 => "Right Shift",
        56 => "Left Alt",
        57 => "Space",
        59..=68 => FUNCTIONS[(code - 59) as usize],
        74 => "Numpad -",
        78 => "Numpad +",
        87 => "F11",
        88 => "F12",
        157 => "Right Control",
        199 => "Home",
        200 => "Up",
        201 => "Page Up",
        203 => "Left",
        205 => "Right",
        207 => "End",
        208 => "Down",
        209 => "Page Down",
        LEFT_BUTTON => "left mouse button",
        RIGHT_BUTTON => "right mouse button",
        226 => "middle mouse button",
        227..=231 => "mouse button",
        WHEEL_UP => "wheel up",
        WHEEL_DOWN => "wheel down",
        _ => "?",
    }
}

/// How many of the latest presses are remembered. A trigger that did not look
/// for so long has lost the older ones.
const REMEMBERED: usize = 256;

/// For how many frames a key that scripts have asked about counts as theirs.
/// Triggers of every frame run 60 times a second, which is not every frame.
const CLAIMED: u64 = 15;

/// For how many frames the console tells that a key was asked about.
const SHOWN: u64 = 600;

/// What is held and what was pressed.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    down: BTreeSet<i64>,
    /// The latest presses, each with its number.
    presses: VecDeque<(u64, i64)>,
    /// The number of the last press.
    count: u64,
    /// The number of the last press that was forgotten: no one sees it.
    forgotten: u64,
    /// The number of the last press before this frame.
    before: u64,
    /// The presses that the code that runs now sees: after the first number, up
    /// to the second. Without it those of this frame.
    watched: Option<(u64, u64)>,
    /// What was let go in this frame.
    released: Vec<i64>,
    frame: u64,
    /// The keys that scripts have asked about by their numbers, and in which
    /// frame last.
    asked: BTreeMap<i64, u64>,
    /// The same for game keys.
    asked_game: BTreeMap<i64, u64>,
}

impl Keys {
    /// Begins a frame. What was pressed before is not of this frame.
    pub fn begin_frame(&mut self) -> Vec<i64> {
        self.frame += 1;
        self.before = self.count;
        std::mem::take(&mut self.released)
    }

    pub fn press(&mut self, code: i64) {
        self.down.insert(code);
        self.count += 1;
        self.presses.push_back((self.count, code));
        while self.presses.len() > REMEMBERED {
            self.presses.pop_front();
        }
    }

    /// A key that is down without having been pressed just now.
    pub fn hold(&mut self, code: i64) {
        self.down.insert(code);
    }

    pub fn release(&mut self, code: i64) {
        self.down.remove(&code);
        self.released.push(code);
    }

    /// Forgets everything that is held or was pressed, as when another screen
    /// opens.
    pub fn clear(&mut self) {
        self.down.clear();
        (self.forgotten, self.before) = (self.count, self.count);
    }

    pub fn down(&self) -> impl Iterator<Item = i64> + '_ {
        self.down.iter().copied()
    }

    pub fn is_down(&self, code: i64) -> bool {
        self.down.contains(&code)
    }

    /// Whether the code that runs now sees a press.
    pub fn is_clicked(&self, code: i64) -> bool {
        let (after, upto) = self.watched.unwrap_or((self.before, self.count));
        let after = after.max(self.forgotten);
        (self.presses.iter()).any(|&(at, of)| of == code && at > after && at <= upto)
    }

    /// The presses of this frame: after the first number, up to the second.
    pub fn of_frame(&self) -> (u64, u64) {
        (self.before, self.count)
    }

    pub fn watch(&mut self, window: Option<(u64, u64)>) {
        self.watched = window;
    }

    /// Writes down that scripts have asked about a key.
    pub fn ask(&mut self, code: i64) {
        self.asked.insert(code, self.frame);
    }

    pub fn ask_game(&mut self, key: i64) {
        self.asked_game.insert(key, self.frame);
    }

    /// Whether scripts have asked about this key a moment ago.
    pub fn is_claimed(&self, code: i64) -> bool {
        let since = self.asked.get(&code);
        since.is_some_and(|at| self.frame - at <= CLAIMED)
    }

    /// The keys and the game keys that scripts have asked about lately.
    pub fn asked(&self) -> (Vec<i64>, Vec<i64>) {
        let lately = |asked: &BTreeMap<i64, u64>| {
            let recent = asked.iter().filter(|(_, at)| self.frame - **at <= SHOWN);
            recent.map(|(key, _)| *key).collect()
        };
        (lately(&self.asked), lately(&self.asked_game))
    }

    /// The latest presses, the last one first.
    pub fn latest(&self, many: usize) -> impl Iterator<Item = i64> + '_ {
        (self.presses.iter().rev().take(many)).map(|&(_, code)| code)
    }
}
impl crate::World {
    /// Whether the game itself heeds a key: not one that a script has omitted,
    /// nor one of the keyboard that scripts ask about while they hold the
    /// camera of a scene, which is then theirs. The second is a choice of
    /// Warhorn.
    pub fn heeds(&self, code: i64) -> bool {
        let taken = code < LEFT_BUTTON
            && self.stage.field.camera.is_manual()
            && self.ui.keys.is_claimed(code);
        !taken && !self.ui.omitted.contains(&code)
    }
}

/// The keys of a game key.
pub fn bound(game_key: i64) -> &'static [i64] {
    let at = usize::try_from(game_key).ok();
    at.and_then(|k| GAME_KEYS.get(k)).copied().unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_seen_in_its_frame_and_a_held_key_stays() {
        let mut keys = Keys::default();
        keys.begin_frame();
        keys.press(17);
        assert!(keys.is_down(17) && keys.is_clicked(17));
        keys.begin_frame();
        assert!(keys.is_down(17) && !keys.is_clicked(17));
        keys.release(17);
        assert!(!keys.is_down(17));
        // A tap shorter than a frame.
        keys.begin_frame();
        keys.press(57);
        keys.release(57);
        assert!(!keys.is_down(57) && keys.is_clicked(57));
    }

    #[test]
    fn a_window_has_its_own_presses_and_clearing_forgets_them() {
        let mut keys = Keys::default();
        keys.begin_frame();
        keys.press(2);
        let first = keys.of_frame().1;
        keys.begin_frame();
        keys.press(3);
        keys.begin_frame();
        // Somebody who looked only before the first press sees both.
        keys.watch(Some((0, keys.of_frame().1)));
        assert!(keys.is_clicked(2) && keys.is_clicked(3));
        keys.watch(Some((first, keys.of_frame().1)));
        assert!(!keys.is_clicked(2) && keys.is_clicked(3));
        keys.watch(None);
        assert!(!keys.is_clicked(3));
        keys.clear();
        keys.watch(Some((0, 100)));
        assert!(!keys.is_clicked(2) && keys.down().count() == 0);
    }

    #[test]
    fn what_scripts_ask_about_is_theirs_for_a_moment() {
        let mut keys = Keys::default();
        keys.begin_frame();
        keys.ask(200);
        assert!(keys.is_claimed(200) && !keys.is_claimed(17));
        (0..=CLAIMED).for_each(|_| {
            keys.begin_frame();
        });
        assert!(!keys.is_claimed(200));
    }

    #[test]
    fn every_game_key_has_keys_with_names() {
        let all = GAME_KEYS.iter().flat_map(|k| k.iter());
        all.for_each(|&code| assert_ne!(name(code), "?", "{code}"));
        assert_eq!(bound(22), [14]);
        assert_eq!(bound(99), [0i64; 0]);
    }
}
