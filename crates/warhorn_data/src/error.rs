use std::fmt;

#[derive(Debug)]
pub enum Error {
    Vfs(warhorn_vfs::Error),
    /// A file could not be parsed.
    Parse {
        file: String,
        message: String,
    },
    NoSuchModule(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vfs(e) => e.fmt(f),
            Self::Parse { file, message } => write!(f, "{file}: {message}"),
            Self::NoSuchModule(name) => write!(f, "there is no module called {name:?}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<warhorn_vfs::Error> for Error {
    fn from(e: warhorn_vfs::Error) -> Self {
        Self::Vfs(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
