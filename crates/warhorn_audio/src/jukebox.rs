//! Which music fits. Every track says in which situations it may begin, and in
//! which it may go on.

use warhorn_formats::text::Track;

/// Situations, as bits in the flags of tracks and of scripts.
pub mod situation {
    pub const TAVERN: i64 = 0x200;
    pub const FIGHT: i64 = 0x400;
    pub const AMBUSH: i64 = 0x1000;
    pub const TOWN: i64 = 0x2000;
    pub const TRAVEL: i64 = 0x1_0000;
    pub const SIEGE: i64 = 0x4_0000;
    pub const TITLE: i64 = 0x40_0000;
    pub const VICTORY: i64 = 0x80_0000;
}

/// The peoples that a track belongs to. Without any, it fits all.
const CULTURES: i64 = 0x3f;
const LOOPING: i64 = 0x40;
const AT_ONCE: i64 = 0x80;
/// It plays to its end, whatever happens.
const PERSISTS: i64 = 0x100;
/// Everything above these bits is a situation.
const SITUATIONS: i64 = !0x1ff;

/// What the music has to fit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mood {
    pub situation: i64,
    pub culture: i64,
}

/// How the track before ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hurry {
    Fade,
    Cut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Everything stays as it is.
    Stay,
    Play {
        track: usize,
        looping: bool,
        hurry: Hurry,
    },
    Silence,
}

pub fn fits(flags: i64, mood: Mood) -> bool {
    let cultures = flags & CULTURES;
    flags & mood.situation & SITUATIONS != 0 && (cultures == 0 || cultures & mood.culture != 0)
}

#[derive(Debug, Default)]
pub struct Jukebox {
    playing: Option<usize>,
    /// Played before, so that it does not come again at once.
    last: Option<usize>,
    /// Tracks that cannot be played.
    broken: Vec<usize>,
}

impl Jukebox {
    pub fn playing(&self) -> Option<usize> {
        self.playing
    }

    /// The track that was chosen has no music in it.
    pub fn give_up(&mut self, track: usize) {
        self.broken.push(track);
        self.playing = None;
    }

    fn begin(&mut self, tracks: &[Track], track: usize, hurry: Hurry) -> Step {
        let flags = tracks[track].flags;
        self.playing = Some(track);
        self.last = Some(track);
        Step::Play {
            track,
            looping: flags & LOOPING != 0,
            hurry: if flags & AT_ONCE != 0 {
                Hurry::Cut
            } else {
                hurry
            },
        }
    }

    /// Finds out what to do. `finished` means that the track has come to its
    /// end, `chance` is a random number.
    pub fn step(
        &mut self,
        tracks: &[Track],
        mood: Mood,
        request: Option<(usize, Hurry)>,
        finished: bool,
        chance: usize,
    ) -> Step {
        let can_play = |track: usize| track < tracks.len() && !self.broken.contains(&track);
        if let Some((track, hurry)) = request.filter(|r| can_play(r.0)) {
            // Asking twice does not start it again.
            if finished || self.playing != Some(track) {
                return self.begin(tracks, track, hurry);
            }
        }
        if let Some(track) = self.playing.filter(|_| !finished) {
            let flags = tracks[track].continue_flags;
            if flags & PERSISTS != 0 || fits(flags, mood) {
                return Step::Stay;
            }
        }
        let mut fitting: Vec<usize> = (0..tracks.len())
            .filter(|&track| can_play(track) && fits(tracks[track].flags, mood))
            .collect();
        if fitting.len() > 1 {
            fitting.retain(|track| Some(*track) != self.last);
        }
        if fitting.is_empty() {
            return match self.playing.take() {
                Some(_) => Step::Silence,
                None => Step::Stay,
            };
        }
        self.begin(tracks, fitting[chance % fitting.len()], Hurry::Fade)
    }
}

#[cfg(test)]
mod tests {
    use super::situation::*;
    use super::*;

    fn tracks() -> Vec<Track> {
        let track = |flags, continue_flags| Track {
            file: String::new(),
            flags,
            continue_flags,
        };
        vec![
            track(TRAVEL, TRAVEL | TOWN),
            track(TRAVEL | 1, TRAVEL | TOWN | 1),
            track(FIGHT, FIGHT),
            track(FIGHT, FIGHT),
            track(PERSISTS, PERSISTS),
            track(TITLE | AT_ONCE | LOOPING, TITLE),
        ]
    }

    fn mood(situation: i64, culture: i64) -> Mood {
        Mood { situation, culture }
    }

    fn track(step: Step) -> Option<usize> {
        match step {
            Step::Play { track, .. } => Some(track),
            _ => None,
        }
    }

    #[test]
    fn music_follows_the_situation() {
        let (tracks, mut box_) = (tracks(), Jukebox::default());
        // Another people's music does not fit.
        for chance in 0..4 {
            let step = Jukebox::default().step(&tracks, mood(TRAVEL, 2), None, false, chance);
            assert_eq!(track(step), Some(0));
        }
        let step = box_.step(&tracks, mood(TRAVEL, 1), None, false, 1);
        assert_eq!(track(step), Some(1));
        // It goes on in the town of the same people, but not in a fight.
        assert_eq!(
            box_.step(&tracks, mood(TOWN, 1), None, false, 0),
            Step::Stay
        );
        let fight = track(box_.step(&tracks, mood(FIGHT, 0), None, false, 0));
        assert_eq!(fight, Some(2));
        // The next one is another one.
        let next = track(box_.step(&tracks, mood(FIGHT, 0), None, true, 0));
        assert_eq!(next, Some(3));
        assert_eq!(
            box_.step(&tracks, mood(0, 0), None, false, 0),
            Step::Silence
        );
        assert_eq!(box_.step(&tracks, mood(0, 0), None, false, 0), Step::Stay);
    }

    #[test]
    fn a_track_that_was_asked_for_plays_to_its_end() {
        let (tracks, mut box_) = (tracks(), Jukebox::default());
        let asked = Some((4, Hurry::Cut));
        let step = box_.step(&tracks, mood(FIGHT, 0), asked, false, 0);
        assert_eq!(
            step,
            Step::Play {
                track: 4,
                looping: false,
                hurry: Hurry::Cut
            }
        );
        assert_eq!(
            box_.step(&tracks, mood(FIGHT, 0), asked, false, 0),
            Step::Stay
        );
        assert_eq!(
            box_.step(&tracks, mood(TRAVEL, 0), None, false, 0),
            Step::Stay
        );
        assert_eq!(
            track(box_.step(&tracks, mood(TRAVEL, 0), None, true, 0)),
            Some(0)
        );
    }

    #[test]
    fn broken_tracks_are_left_out() {
        let (tracks, mut box_) = (tracks(), Jukebox::default());
        assert_eq!(
            track(box_.step(&tracks, mood(FIGHT, 0), None, false, 0)),
            Some(2)
        );
        box_.give_up(2);
        assert_eq!(
            track(box_.step(&tracks, mood(FIGHT, 0), None, false, 0)),
            Some(3)
        );
        box_.give_up(3);
        assert_eq!(
            box_.step(&tracks, mood(FIGHT, 0), None, false, 0),
            Step::Stay
        );
        let title = box_.step(&tracks, mood(TITLE, 0), None, false, 0);
        assert!(matches!(
            title,
            Step::Play {
                looping: true,
                hurry: Hurry::Cut,
                ..
            }
        ));
    }
}
