# Changelog

## 0.1.1

### Added

- Use `Document::ensure_toml_table_header` to create a missing TOML table header,
  expand an inline table into a `[table]`, or expand a nonempty array of inline
  tables into `[[table]]` entries. The method preserves values and leaves existing
  headers unchanged. [#30](https://github.com/zakstucke/zetch/pull/30)

### Fixed

- Deleting the first item in a YAML sequence no longer leaves an extra blank
  line or a leading space in a flow sequence. Deleting the first key in a list
  item keeps the next key on the same line as the dash.
  [#29](https://github.com/zakstucke/zetch/pull/29)

### Maintenance

- Updated dependencies, including `nondestructive` and `rstest`, and refreshed
  CI actions and test tools. [#29](https://github.com/zakstucke/zetch/pull/29)
- Fixed the publish recipe to accept both `crates.io` and `crates-io` and
  recognize `publish = true` and explicit registry lists.
  [#26](https://github.com/zakstucke/zetch/pull/26)
- Linked the crate README and license from the repository root.
  [#30](https://github.com/zakstucke/zetch/pull/30)
