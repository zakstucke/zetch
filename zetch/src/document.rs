//! A loaded json/yaml/toml document that can be read, edited and written back.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    Result,
    prelude::*,
    read_write::{
        delete::handle_delete, filetype::FileType, handle_ensure_toml_table_header,
        put::handle_put, read::handle_read,
    },
};

/// The path segment the put core interprets as "append to this array".
const APPEND_SENTINEL: &str = "-1";

/// A parsed json/yaml/toml document held in memory, with format-preserving edits.
///
/// Construct one from a string ([`from_str`](Document::from_str)), bytes
/// ([`from_slice`](Document::from_slice)), any reader ([`from_reader`](Document::from_reader)),
/// or a file ([`open`](Document::open), which infers the [`FileType`] and remembers the path
/// for [`save`](Document::save)). Then [`read`](Document::read)/[`put`](Document::put)/
/// [`delete`](Document::delete) as many times as you like against the single parse, and emit
/// the result with [`as_str`](Document::as_str), [`into_string`](Document::into_string),
/// [`to_writer`](Document::to_writer) or [`save`](Document::save).
///
/// ```
/// use zetch::{Document, FileType};
///
/// let mut doc = Document::from_str("[server]\nport = 8080 # keep me\n", FileType::Toml)?;
/// doc.put(["server", "port"], 9090)?;
/// doc.put(["server", "host"], "localhost")?;
/// assert!(doc.as_str().contains("port = 9090 # keep me")); // comment preserved
/// let port: u16 = doc.read_as(["server", "port"])?;
/// assert_eq!(port, 9090);
/// # Ok::<(), zetch::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Document {
    contents: String,
    filetype: FileType,
    /// The file this document was opened from, if any; the target for [`Document::save`].
    target: Option<PathBuf>,
    /// Whether `contents` has changed since it was loaded / last saved.
    dirty: bool,
}

impl Document {
    /// Build a document from in-memory `contents` of the given [`FileType`].
    ///
    /// Errors immediately if `contents` is not valid for `filetype`.
    #[allow(clippy::should_implement_trait)] // Can't be `FromStr`: needs the `filetype` argument.
    pub fn from_str(contents: &str, filetype: FileType) -> Result<Self> {
        Self::build(contents.to_owned(), filetype, None)
    }

    /// Build a document from in-memory `bytes` (interpreted as UTF-8) of the given [`FileType`].
    pub fn from_slice(bytes: &[u8], filetype: FileType) -> Result<Self> {
        let contents = core::str::from_utf8(bytes).context(Error::FileSyntaxError)?;
        Self::build(contents.to_owned(), filetype, None)
    }

    /// Build a document by reading all of `reader` (interpreted as UTF-8) of the given [`FileType`].
    pub fn from_reader(mut reader: impl Read, filetype: FileType) -> Result<Self> {
        let mut contents = String::new();
        reader
            .read_to_string(&mut contents)
            .context(Error::InternalError)?;
        Self::build(contents, filetype, None)
    }

    /// Open a file, inferring the [`FileType`] from its extension (falling back to content
    /// sniffing) and remembering the path so [`save`](Document::save) can write back to it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let contents = read_existing_file(path)?;
        let filetype = FileType::infer(Some(path), &contents)?;
        Self::build(contents, filetype, Some(path.to_path_buf()))
    }

    /// Like [`open`](Document::open) but with an explicit [`FileType`], for when the file's
    /// extension is missing or misleading.
    pub fn open_as(path: impl AsRef<Path>, filetype: FileType) -> Result<Self> {
        let path = path.as_ref();
        let contents = read_existing_file(path)?;
        Self::build(contents, filetype, Some(path.to_path_buf()))
    }

    fn build(contents: String, filetype: FileType, target: Option<PathBuf>) -> Result<Self> {
        filetype.validate_file(&contents)?;
        Ok(Self {
            contents,
            filetype,
            target,
            dirty: false,
        })
    }

    /// Read the value at `path`.
    pub fn read(&self, path: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Value> {
        handle_read(path, self.filetype, &self.contents)
    }

    /// Read the value at `path` and deserialize it into `T`.
    pub fn read_as<T: DeserializeOwned>(
        &self,
        path: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<T> {
        serde_json::from_value(self.read(path)?).context(Error::CoercionError)
    }

    /// Put `value` at `path`, creating intermediary objects/arrays as needed.
    ///
    /// Returns `true` if the document changed (comments and formatting are preserved).
    pub fn put(
        &mut self,
        path: impl IntoIterator<Item = impl AsRef<str>>,
        value: impl Serialize,
    ) -> Result<bool> {
        self.put_inner(path, value, false)
    }

    /// Create a TOML `[table]` header or expand an inline table or array of inline tables.
    ///
    /// Arrays use `[[table]]` headers and must be nonempty. Array indexes must already exist.
    /// Returns `true` if changed. Preserves values; other leaf tables stay inline.
    ///
    /// Ambiguous comment blocks and commented inline arrays return
    /// [`Error::UnsupportedCommentLayout`]; normalize their comments or use explicit headers first.
    pub fn ensure_toml_table_header(
        &mut self,
        path: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<bool> {
        if self.filetype != FileType::Toml {
            return Err(zerr!(
                Error::FileCmdUsageError,
                "ensure_toml_table_header requires a TOML document."
            ));
        }
        let owned = owned_path(path);
        let contents = handle_ensure_toml_table_header(&borrowed_path(&owned), &self.contents)?;
        Ok(self.apply_contents(contents))
    }

    /// Put `value` at `path` only if nothing is already there, the classic "seed a default"
    /// operation. Returns `true` if the value was written, `false` if a value already existed.
    pub fn put_if_missing(
        &mut self,
        path: impl IntoIterator<Item = impl AsRef<str>>,
        value: impl Serialize,
    ) -> Result<bool> {
        self.put_inner(path, value, true)
    }

    /// Append `value` to the array at `path`, creating any missing intermediary containers.
    /// Returns `true` (an append always changes the document).
    ///
    /// This is the type-safe equivalent of the CLI's `-1` index shorthand, which the typed API
    /// deliberately does not accept in [`put`](Document::put).
    pub fn push(
        &mut self,
        path: impl IntoIterator<Item = impl AsRef<str>>,
        value: impl Serialize,
    ) -> Result<bool> {
        let mut owned = owned_path(path);
        owned.push(APPEND_SENTINEL.to_owned());
        let refs = borrowed_path(&owned);
        self.apply_put(&refs, value, false, true)
    }

    fn put_inner(
        &mut self,
        path: impl IntoIterator<Item = impl AsRef<str>>,
        value: impl Serialize,
        only_if_missing: bool,
    ) -> Result<bool> {
        let owned = owned_path(path);
        let refs = borrowed_path(&owned);
        // `allow_append: false`: `-1` is a CLI-only shorthand, not a typed-API index.
        self.apply_put(&refs, value, only_if_missing, false)
    }

    fn apply_put(
        &mut self,
        refs: &[&str],
        value: impl Serialize,
        only_if_missing: bool,
        allow_append: bool,
    ) -> Result<bool> {
        let value = serde_json::to_value(value).context(Error::InvalidPutValue)?;
        let contents = handle_put(
            &value,
            refs,
            self.filetype,
            &self.contents,
            only_if_missing,
            allow_append,
        )?;
        Ok(self.apply_contents(contents))
    }

    /// Get the value at `path`, or `None` if `path` does not resolve to a value (a key/index
    /// along the way is missing, or the path descends into a scalar).
    ///
    /// Unlike [`read`](Document::read), a missing path is `Ok(None)` rather than an error; `Err`
    /// is reserved for genuine failures.
    pub fn get(&self, path: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Option<Value>> {
        match self.read(path) {
            Ok(value) => Ok(Some(value)),
            Err(Error::FilePathError(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Like [`get`](Document::get) but deserializes the value into `T`.
    pub fn get_as<T: DeserializeOwned>(
        &self,
        path: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Option<T>> {
        match self.get(path)? {
            Some(value) => Ok(Some(
                serde_json::from_value(value).context(Error::CoercionError)?,
            )),
            None => Ok(None),
        }
    }

    /// Whether `path` resolves to a value.
    pub fn exists(&self, path: impl IntoIterator<Item = impl AsRef<str>>) -> Result<bool> {
        Ok(self.get(path)?.is_some())
    }

    /// Delete the value at `path`. Returns `true` if the document changed.
    pub fn delete(&mut self, path: impl IntoIterator<Item = impl AsRef<str>>) -> Result<bool> {
        let owned = owned_path(path);
        let refs = borrowed_path(&owned);
        let contents = handle_delete(&refs, self.filetype, &self.contents)?;
        Ok(self.apply_contents(contents))
    }

    fn apply_contents(&mut self, contents: Option<String>) -> bool {
        if let Some(contents) = contents {
            self.contents = contents;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// The current document contents.
    pub fn as_str(&self) -> &str {
        &self.contents
    }

    /// Consume the document, returning its contents.
    pub fn into_string(self) -> String {
        self.contents
    }

    /// The [`FileType`] of this document.
    pub const fn filetype(&self) -> FileType {
        self.filetype
    }

    /// The file this document was opened from, if any.
    pub fn path(&self) -> Option<&Path> {
        self.target.as_deref()
    }

    /// Write the current contents to `writer`.
    pub fn to_writer(&self, mut writer: impl Write) -> Result<()> {
        writer
            .write_all(self.contents.as_bytes())
            .context(Error::InternalError)?;
        Ok(())
    }

    /// Write the current contents back to the file this document was [`open`](Document::open)ed
    /// from, but only if it has actually changed since it was opened or last saved, so an
    /// unedited (or no-op-edited) document never rewrites the file.
    ///
    /// Errors if the document was built from a string/slice/reader (there is no file to write to);
    /// use [`save_as`](Document::save_as), [`into_string`](Document::into_string) or
    /// [`to_writer`](Document::to_writer) instead.
    pub fn save(&mut self) -> Result<()> {
        if self.target.is_none() {
            return Err(zerr!(
                Error::FileCmdUsageError,
                "Document was not opened from a file; use save_as(), into_string() or to_writer() instead."
            ));
        }
        if self.dirty {
            let path = self.target.as_deref().expect("target present");
            std::fs::write(path, &self.contents).context(Error::InternalError)?;
            self.dirty = false;
        }
        Ok(())
    }

    /// Write the current contents to `path` unconditionally (regardless of where this document
    /// came from, or whether it changed).
    pub fn save_as(&self, path: impl AsRef<Path>) -> Result<()> {
        std::fs::write(path.as_ref(), &self.contents).context(Error::InternalError)?;
        Ok(())
    }
}

impl core::fmt::Display for Document {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.contents)
    }
}

fn read_existing_file(path: &Path) -> Result<String> {
    if !path.exists() {
        return Err(zerr!(
            Error::FileNotFound,
            "File not found: '{}'.",
            path.display()
        ));
    }
    std::fs::read_to_string(path).context(Error::InternalError)
}

fn owned_path(path: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    path.into_iter().map(|s| s.as_ref().to_owned()).collect()
}

fn borrowed_path(path: &[String]) -> Vec<&str> {
    path.iter().map(String::as_str).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn yaml_integer_in_inserted_object_stays_integer() {
        let mut document = Document::from_str("jobs:\n  existing: true\n", FileType::Yaml).unwrap();
        document
            .put(
                ["jobs", "test"],
                json!({ "runs-on": "ubuntu-latest", "timeout-minutes": 10 }),
            )
            .unwrap();

        assert!(document.as_str().contains("timeout-minutes: 10"));
        assert!(!document.as_str().contains("timeout-minutes: 10.0"));
    }

    #[test]
    fn push_appends_to_array() {
        let mut doc = Document::from_str(r#"{"items": ["a"]}"#, FileType::Json).unwrap();
        assert!(doc.push(["items"], "b").unwrap());
        assert_eq!(doc.read(["items"]).unwrap(), json!(["a", "b"]));
    }

    #[test]
    fn put_rejects_negative_one_index() {
        let mut doc = Document::from_str(r#"{"items": ["a"]}"#, FileType::Json).unwrap();
        // "-1" is a CLI-only append shorthand; the typed API must not treat it as magic.
        let err = doc.put(["items", "-1"], "b").unwrap_err();
        assert!(matches!(err, Error::InvalidPutValue(_)), "got {err:?}");
        // The document is unchanged by the rejected put.
        assert_eq!(doc.read(["items"]).unwrap(), json!(["a"]));
    }
}
