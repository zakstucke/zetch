# Changelog

## Unreleased

- **JSON** — Fixed array deletion removing the wrong item, or none, when comments or blank lines precede the target.
- Path errors identify the failing key without dumping the containing value.

## 0.1.2

- **TOML** — Improved `ensure_toml_table_header` ordering and spacing.

## 0.1.1

- **TOML** — Added `Document::ensure_toml_table_header` to create missing headers
  or expand inline tables and arrays of inline tables while preserving comments.
  [#30](https://github.com/zakstucke/zetch/pull/30) [#32](https://github.com/zakstucke/zetch/pull/32)
- **YAML** — Fixed extra whitespace after deleting the first list item or
  the first key in a list item. [#29](https://github.com/zakstucke/zetch/pull/29)
