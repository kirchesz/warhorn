//! The sounds of a module. They are read and decoded by helpers in the
//! background, each when it is needed for the first time.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use warhorn_data::{Module, Resources};
use warhorn_formats::text::Sounds;
use warhorn_vfs::GameDir;

use crate::clip::Clip;

const HELPERS: usize = 2;

/// How far a sample is.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Ready(Arc<Clip>),
    /// It is being read.
    Coming,
    /// There is no such file, or it is broken.
    Missing,
}

type Read = (usize, Result<Clip, String>);

#[derive(Resource)]
pub struct Bank {
    pub(crate) sounds: Sounds,
    numbers: HashMap<String, usize>,
    /// The file of each sample.
    files: Vec<Option<PathBuf>>,
    /// The files of the music.
    pub(crate) tracks: Vec<Option<PathBuf>>,
    pub(crate) game: GameDir,
    known: HashMap<usize, State>,
    requests: Sender<(usize, PathBuf)>,
    /// Only the bank listens, but it is shared between threads.
    answers: Mutex<Receiver<Read>>,
    /// What cannot be played, without duplicates.
    pub missing: BTreeSet<String>,
}

impl Bank {
    pub fn new(game: &GameDir, data: &Resources, module: &Module) -> Self {
        let sounds = module.sounds.clone().unwrap_or(Sounds {
            samples: Vec::new(),
            sounds: Vec::new(),
        });
        let (requests, waiting) = channel::<(usize, PathBuf)>();
        let (done, answers) = channel();
        let waiting = Arc::new(Mutex::new(waiting));
        for _ in 0..HELPERS {
            let (waiting, done, game) = (Arc::clone(&waiting), done.clone(), game.clone());
            // They stop when the bank is gone.
            std::thread::spawn(move || {
                loop {
                    let request = match waiting.lock() {
                        Ok(waiting) => waiting.recv(),
                        Err(_) => return,
                    };
                    let Ok((sample, file)) = request else { return };
                    let clip = (game.read(&file).map_err(|e| e.to_string()))
                        .and_then(|data| Clip::decode(&data))
                        .map_err(|e| format!("{}: {e}", file.display()));
                    if done.send((sample, clip)).is_err() {
                        return;
                    }
                }
            });
        }
        let owned = |path: Option<&std::path::Path>| path.map(PathBuf::from);
        Self {
            numbers: (sounds.sounds.iter().enumerate())
                .map(|(number, sound)| (sound.id.trim_start_matches("snd_").to_owned(), number))
                .collect(),
            files: (sounds.samples.iter())
                .map(|(name, _)| owned(data.sound(name)))
                .collect(),
            tracks: (module.music.iter())
                .map(|track| owned(data.track(&track.file)))
                .collect(),
            sounds,
            game: game.clone(),
            known: HashMap::new(),
            requests,
            answers: Mutex::new(answers),
            missing: BTreeSet::new(),
        }
    }

    /// The number of a sound, given with or without `snd_`.
    pub fn find(&self, name: &str) -> Option<usize> {
        let name = name.trim_start_matches("snd_");
        self.numbers.get(name).copied()
    }

    /// How many sounds the module has.
    pub fn len(&self) -> usize {
        self.sounds.sounds.len()
    }

    /// How many samples have been read, and how many seconds they last.
    pub fn read(&self) -> (usize, f32) {
        let ready = self.known.values().filter_map(|state| match state {
            State::Ready(clip) => Some(clip.seconds()),
            _ => None,
        });
        ready.fold((0, 0.0), |(count, sum), seconds| (count + 1, sum + seconds))
    }

    pub fn is_empty(&self) -> bool {
        self.sounds.sounds.is_empty()
    }

    pub fn flags(&self, sound: usize) -> i64 {
        self.sounds.sounds.get(sound).map_or(0, |s| s.flags)
    }

    /// The samples from which a sound chooses one.
    pub fn samples(&self, sound: usize) -> Vec<usize> {
        let samples = self.sounds.sounds.get(sound).map(|s| s.samples.as_slice());
        (samples.unwrap_or_default().iter())
            .filter_map(|(sample, _)| usize::try_from(*sample).ok())
            .filter(|sample| *sample < self.files.len())
            .collect()
    }

    /// Takes what the helpers have read.
    fn collect(&mut self) {
        let Ok(answers) = self.answers.get_mut() else {
            return;
        };
        while let Ok((sample, clip)) = answers.try_recv() {
            let state = match clip {
                Ok(clip) => State::Ready(Arc::new(clip)),
                Err(error) => {
                    self.missing.insert(error);
                    State::Missing
                }
            };
            self.known.insert(sample, state);
        }
    }

    /// Asks for a sample. The first time, it takes a moment to come.
    pub fn sample(&mut self, sample: usize) -> State {
        self.collect();
        if let Some(state) = self.known.get(&sample) {
            return state.clone();
        }
        let file = self.files.get(sample).cloned().flatten();
        let sent = file.is_some_and(|file| self.requests.send((sample, file)).is_ok());
        let state = if sent {
            State::Coming
        } else {
            let name = self.sounds.samples.get(sample).map_or("", |s| s.0.as_str());
            self.missing.insert(format!("sound {name}"));
            State::Missing
        };
        self.known.insert(sample, state.clone());
        state
    }

    /// Gets a sound ready that will be needed soon.
    pub fn prepare(&mut self, sound: usize) {
        for sample in self.samples(sound) {
            self.sample(sample);
        }
    }
}
