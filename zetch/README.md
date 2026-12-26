# zetch

Read, write and delete sections of `json`/`yaml`/`toml` files from the command line or
from Rust, **preserving comments and formatting**.

`zetch` traverses a document by a `.`-separated path and lets you read a value, put/modify
a value, or delete a value in place. Edits are format-preserving: surrounding comments,
key ordering and whitespace are kept intact wherever the underlying format allows.

- Works with `json` (including `//` and `/* */` comments), `yaml`/`yml`, and `toml`.
- Filetype is inferred from the file extension, or from the contents when the extension is
  unknown; it can also be forced with `--json` / `--yaml` / `--toml`.
- Usable as a **CLI** (`zetch`) and as a **library** (`zetch::{read, put, delete, ...}`).

## Install

CLI:

```bash
cargo install zetch
```

Library:

```bash
cargo add zetch
```

## CLI usage

```
zetch <COMMAND>

Commands:
  read     Read a section of a json/yaml/toml file, output as json
  put      Put/modify a section, preserving comments and formatting
  del      Delete a section, preserving comments and formatting  [alias: delete]
  version  Display zetch's version
```

The first argument (`<source>`) is either a **filepath** or the file **contents as a
string**. When contents are passed as a string, `put`/`del` print the modified document to
stdout instead of writing to a file.

### read

```bash
# Given config.toml containing [server] port = 8080

zetch read config.toml server.port          # -> 8080   (raw output)
zetch read config.toml server.port -o json   # -> 8080   (json output)
zetch read config.json user.name             # -> Alice  (raw strings are unquoted)
```

### put

```bash
# Values are strings by default; use --coerce to write another type.
zetch put config.toml server.port 9090 --coerce int
zetch put config.json user.name "Bob"
zetch put config.yaml features.beta true --coerce bool

# Intermediary objects/arrays are created as needed.
# Use index -1 to append to an array.
zetch put config.json servers.-1 '{"host":"a"}' --coerce json
```

`--coerce` accepts: `json`, `str`, `int`, `float`, `bool`.

### del

```bash
zetch del config.toml server.port
zetch delete config.json user.name   # `delete` is an alias for `del`
```

### version

```bash
zetch version                       # zetch <version> (<path-to-binary>)
zetch version --output-format json
zetch --version
```

## Library usage

The same operations are available programmatically, so program-to-program use doesn't need
to shell out to the binary. Everything goes through the `Document` handle. Its methods return
`zetch::Result<T>` (`Result<T, zetch::Error>`), and `zetch::Error` implements `std::error::Error`,
so there is no need to depend on zetch's internal error library. Values are anything `Serialize`;
paths are any iterator of string-likes.

### `Document` handle

Parse once, apply as many edits as you like, then emit. Constructors mirror serde
(`from_str` / `from_slice` / `from_reader`), plus `open` for files (infers the filetype and
remembers the path for `save`):

```rust
use zetch::{Document, FileType};

let mut doc = Document::from_str("[server]\nport = 8080 # keep me\n", FileType::Toml)?;
doc.put(["server", "port"], 9090)?;         // returns `true` if it changed
doc.put(["server", "host"], "localhost")?;
assert!(doc.as_str().contains("port = 9090 # keep me")); // comment preserved

let port: u16 = doc.read_as(["server", "port"])?;        // typed read
assert_eq!(port, 9090);

let out: String = doc.into_string();                     // or `to_writer(w)`
# let _ = out;
# Ok::<(), zetch::Error>(())
```

```rust,no_run
use zetch::Document;

// `open` infers the filetype from the extension and lets `save` write back:
let mut doc = Document::open("config.toml")?;
doc.put(["server", "port"], 9090)?;
doc.delete(["server", "legacy"])?;
doc.save()?;                                 // one write, after both edits
# Ok::<(), zetch::Error>(())
```

Append to an array with `push` (the type-safe equivalent of the CLI's `-1` index; the typed
API does not accept `-1` as a magic index), seed defaults with `put_if_missing`, and read
optionally with `get` / `get_as` / `exists` (a missing path is `None`, not an error):

```rust
use zetch::{Document, FileType};

let mut doc = Document::from_str("{\"server\": {\"hosts\": [\"a\"], \"port\": 8080}}", FileType::Json)?;

doc.push(["server", "hosts"], "b")?;                  // -> ["a", "b"]
doc.put_if_missing(["server", "host"], "localhost")?; // writes (was absent)
doc.put_if_missing(["server", "port"], 1)?;           // no-op (already 8080)

let tls: Option<bool> = doc.get_as(["server", "tls"])?; // None
let port: Option<u16> = doc.get_as(["server", "port"])?; // Some(8080)
assert_eq!((tls, port), (None, Some(8080)));
assert!(doc.exists(["server", "host"])?);
# Ok::<(), zetch::Error>(())
```

Other handle conveniences: `save_as(path)` (write any document, including string-built ones,
to a chosen file), `open_as(path, filetype)` (force the filetype when the extension is wrong or
absent), and `Display` (prints the current contents).

Use `ensure_toml_table_header` to create a TOML table header or expand an existing
inline table. Existing nonempty arrays of inline tables expand into `[[table]]` headers.

```rust
use zetch::{Document, FileType};

let mut doc = Document::from_str("", FileType::Toml)?;
doc.ensure_toml_table_header(["workspace", "lints", "rust"])?;
doc.put_if_missing(["workspace", "lints", "rust", "unknown_lints"], "allow")?;
# Ok::<(), zetch::Error>(())
```

This produces:

```toml
[workspace.lints.rust]
unknown_lints = "allow"
```

Values are preserved and other leaf tables stay inline.
Does nothing if `path` already has a table header.

New sibling sections follow call order. Unsupported comment layouts return
`Error::UnsupportedCommentLayout` without edits.

A one-shot read or edit of a file is still a one-liner via the handle:

```rust,no_run
use zetch::Document;

let name: String = Document::open("config.json")?.read_as(["user", "name"])?;

let mut doc = Document::open("config.toml")?;
doc.put(["server", "port"], 9090)?;
doc.save()?; // writes only if the value actually changed
# Ok::<(), zetch::Error>(())
```

## License

MIT, see [LICENSE](./LICENSE).
