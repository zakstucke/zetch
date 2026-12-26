use core::fmt::Display;

/// The error type returned by all of zetch's public methods.
///
/// Each variant is a category you can match on; it carries a human-readable message.
/// Implements [`std::error::Error`], so it drops straight into `?`, `anyhow`, `thiserror` and
/// friends. Marked `#[non_exhaustive]` so new categories aren't a breaking change.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A value could not be coerced to the requested type.
    #[error("{0}")]
    CoercionError(String),
    /// The file command / API was used incorrectly.
    #[error("{0}")]
    FileCmdUsageError(String),
    /// A referenced file does not exist.
    #[error("{0}")]
    FileNotFound(String),
    /// A file's contents don't match the expected syntax.
    #[error("{0}")]
    FileSyntaxError(String),
    /// A path doesn't match the document's structure.
    #[error("{0}")]
    FilePathError(String),
    /// The requested edit cannot safely preserve the document's comment layout.
    #[error("{0}")]
    UnsupportedCommentLayout(String),
    /// A value cannot be used in the current context.
    #[error("{0}")]
    InvalidPutValue(String),
    /// An unexpected internal error; please report it.
    #[error(
        "internal zetch error (please report at https://github.com/zakstucke/zetch/issues): {0}"
    )]
    InternalError(String),
}

impl Error {
    /// Append a line of context to this error's message.
    #[must_use]
    pub(crate) fn attach(self, extra: impl Display) -> Self {
        self.map_message(|m| {
            if m.is_empty() {
                extra.to_string()
            } else {
                format!("{m}\n{extra}")
            }
        })
    }

    fn map_message(self, f: impl FnOnce(String) -> String) -> Self {
        match self {
            Self::CoercionError(m) => Self::CoercionError(f(m)),
            Self::FileCmdUsageError(m) => Self::FileCmdUsageError(f(m)),
            Self::FileNotFound(m) => Self::FileNotFound(f(m)),
            Self::FileSyntaxError(m) => Self::FileSyntaxError(f(m)),
            Self::FilePathError(m) => Self::FilePathError(f(m)),
            Self::UnsupportedCommentLayout(m) => Self::UnsupportedCommentLayout(f(m)),
            Self::InvalidPutValue(m) => Self::InvalidPutValue(f(m)),
            Self::InternalError(m) => Self::InternalError(f(m)),
        }
    }
}

/// Internal extension: turn a foreign error into an [`Error`] variant, using the foreign error's
/// `Display` as the message. `foo().context(Error::FileSyntaxError)?`.
pub trait Context<T> {
    fn context(self, variant: fn(String) -> Error) -> Result<T, Error>;
}

impl<T, E: Display> Context<T> for Result<T, E> {
    fn context(self, variant: fn(String) -> Error) -> Result<T, Error> {
        self.map_err(|e| variant(e.to_string()))
    }
}

/// Internal extension: append extra context to an already-[`Error`] result.
pub trait Attach<T> {
    fn attach(self, extra: impl Display) -> Result<T, Error>;
    fn attach_with<D: Display>(self, f: impl FnOnce() -> D) -> Result<T, Error>;
}

impl<T> Attach<T> for Result<T, Error> {
    fn attach(self, extra: impl Display) -> Self {
        self.map_err(|e| e.attach(extra))
    }

    fn attach_with<D: Display>(self, f: impl FnOnce() -> D) -> Self {
        self.map_err(|e| e.attach(f()))
    }
}

/// Internal: build an [`Error`] variant with an optional formatted message.
///
/// E.g. `zerr!(Error::FileNotFound, "Failed to read file: {}", e)`.
#[doc(hidden)]
#[macro_export]
macro_rules! zerr {
    ($variant:expr $(,)?) => {{
        ($variant)(::std::string::String::new())
    }};
    ($variant:expr, $($arg:tt)+) => {{
        ($variant)(::std::format!($($arg)+))
    }};
}

/// Internal: build an [`Error::InternalError`] with an optional formatted message.
#[doc(hidden)]
#[macro_export]
macro_rules! zerr_int {
    () => {{
        $crate::Error::InternalError(::std::string::String::new())
    }};
    ($($arg:tt)+) => {{
        $crate::Error::InternalError(::std::format!($($arg)+))
    }};
}
