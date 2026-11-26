// === AUTOBLOCK START: FLAGS ===
#![warn(clippy::pedantic)]
#![warn(clippy::nursery)]
#![warn(clippy::cargo)]
#![allow(clippy::type_complexity)]
#![allow(clippy::module_inception)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::option_if_let_else)]
#![allow(clippy::uninlined_format_args)]
#![allow(clippy::significant_drop_tightening)]
#![allow(clippy::items_after_statements)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::multiple_crate_versions)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_precision_loss)]
#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]
#![allow(clippy::too_long_first_doc_paragraph)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::return_self_not_must_use)]
#![allow(clippy::future_not_send)]
#![allow(unknown_lints, clippy::unused_async_trait_impl)]
#![allow(clippy::similar_names)]
#![allow(clippy::unnecessary_wraps)]
#![allow(clippy::unused_self)]
#![allow(clippy::used_underscore_binding)]
#![allow(clippy::used_underscore_items)]
#![allow(clippy::assert_is_empty)]
#![allow(clippy::redundant_pub_crate)]
#![allow(async_fn_in_trait)]
#![cfg_attr(all(doc, CHANNEL_NIGHTLY), feature(doc_cfg))]
// === AUTOBLOCK END: FLAGS ===

//! Read, write and delete sections of `json`/`yaml`/`toml` documents, preserving comments
//! and formatting.
//!
//! Everything goes through the [`Document`] handle: construct one from a string
//! ([`from_str`](Document::from_str)), bytes ([`from_slice`](Document::from_slice)), a reader
//! ([`from_reader`](Document::from_reader)) or a file ([`open`](Document::open), which infers
//! the [`FileType`] and remembers the path), then [`read`](Document::read)/[`put`](Document::put)/
//! [`delete`](Document::delete) as many times as you like against the single parse, and emit the
//! result with [`as_str`](Document::as_str) / [`into_string`](Document::into_string) /
//! [`to_writer`](Document::to_writer) / [`save`](Document::save).
//!
//! All fallible methods return [`Result`], an alias for `Result<T, Error>`. The [`Error`]
//! type implements [`std::error::Error`], so it composes with `?`, `anyhow` and `thiserror`.
//!
//! ```
//! use zetch::{Document, FileType};
//!
//! let mut doc = Document::from_str("[server]\nport = 8080 # keep me\n", FileType::Toml)?;
//! doc.put(["server", "port"], 9090)?;
//! assert!(doc.as_str().contains("port = 9090 # keep me")); // comment preserved
//! let port: u16 = doc.read_as(["server", "port"])?;
//! assert_eq!(port, 9090);
//! # Ok::<(), zetch::Error>(())
//! ```

mod document;
mod error;
mod read_write;

mod arg_matcher;
mod args;
mod coerce;
mod prelude;
mod run;

pub use document::Document;
pub use error::Error;
pub use read_write::filetype::FileType;

/// The result type returned by zetch's public functions; shorthand for `Result<T, Error>`
/// (see [`Error`]).
pub type Result<T> = core::result::Result<T, Error>;

#[doc(hidden)]
// Public only so the `zetch` binary (`main.rs`) can invoke it; not a stable API.
pub use run::run;
