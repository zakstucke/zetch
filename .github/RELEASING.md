<!-- AUTOBLOCK START: CRATE-VERSION-USAGE -->
# Releases

CI validates releases on ready-for-review pull requests. Draft PRs skip all CI
jobs; marking a PR ready starts CI, and converting it back to draft cancels the
ongoing PR run. In `Publish` mode, successful default-branch runs also publish
after tests, Clippy, hooks, and release checks pass.
`Validate` mode runs the same checks without publishing. There is no local
publishing recipe.

## Requiring CI before merging

After the workflow has run, require **CI Gate** in GitHub's branch protection or
ruleset settings. It covers all generated validation jobs and their prerequisites,
including release validation, but excludes publishing and handwritten workflows.
Successful or automatically skipped checks pass; failed or cancelled checks block
merging. Publishing on the default branch also requires CI Gate to pass.
Draft PRs skip the gate itself. Keep its name stable once required.

Publishing also directly needs `release-plan` and `release-validation` to read
their publication eligibility and validated-bundle outputs. GitHub exposes outputs
only from direct dependencies; CI Gate supplies the overall validation result.

## Preparing a release

1. Commit your changes and the required version bumps. Update both a crate's
   `package.version` and its root workspace dependency reference.
2. Run local checks if useful, then mark the PR ready for review. CI checks
   dependency policy, public API compatibility, package builds, documentation,
   and selected asset archives.
3. Merge after checks pass. The default-branch run validates again and publishes
   pending versions. Asset builds from PR runs are not reused after merge.

### Crate version policy

- Changes to tracked crate files included in Cargo's package require a version bump.
  Files excluded from the package do not; deleted packaged files and changes to
  package membership still count. Submodule changes inside a crate conservatively
  require a bump, even if excluded; version checks do not fetch submodule contents.
- Compatible version-only updates to inherited runtime/build dependencies do not
  require a consumer bump; inherited dev-dependency changes are also exempt.
- Breaking dependency updates, changed features or sources, and changed prereleases
  require a bump. Uncertain compatibility is treated conservatively.
- Compatibility follows Cargo's leftmost nonzero version component: `1.2.3 → 1.3.0`
  and `0.1.0 → 0.1.1` are compatible; `1 → 2`, `0.1 → 0.2`, and `0.0.1 → 0.0.2`
  are breaking. The dependency checker proves upgrades only for complete stable versions.
- Workspace references to publishable local crates must match their package versions.

The source-change checker compares against the PR's merge base. The release
validator also checks published dependencies and runs `cargo semver-checks`
against the registry's public API baseline.

For an intentional break, add a reviewed `.github/release-exceptions.toml` entry:

```toml
[[exception]]
crate = "example"
version = "0.2.0"
check = "api-compatibility"
reason = "Removed API after coordinated consumer migration"
```

Supported checks are `api-compatibility` and `dependency-policy`. Exceptions are
specific to a crate/version/check and never bypass missing bumps, failed builds,
registry failures, or checker crashes.

### Waive a version bump

To accept changed source without bumping its version, commit this section in
`.github/release-exceptions.toml` with a new ID for each PR:

```toml
[version-bump-waiver]
id = "pr-102"
reason = "Generated comments only; no version bump needed."
```

Both fields must be non-empty. The committed ID must differ from its value at the
Git merge base; uncommitted edits are ignored. The waiver covers the whole compared
range, including later edits. Reasons may be reused, but changing only the reason
or deleting the section does not activate it. Unlike crate/version/check exceptions,
a waiver applies to the whole change.

CI lists each waived crate and its reason. Only exactly unchanged versions are
waived; every other check still applies. Waived source receives API and
documentation checks, plus package checks if that version is unpublished.
Already-published versions are never uploaded, so their package checks run once
the version is bumped.

A waiver never selects a crate for publication. An unpublished waived version can
still release if recovery, registry migration, or a dependency selects it.
Already-published waived versions upload neither crates nor docs, even to a new
docs destination; publish a new version when those docs are needed.

Validation-only runs skip publication and leave the checkpoint unchanged, so checks
may repeat until a normal release.

### Local validation

Run from the repository root:

```sh
# Fast source-change/version check; replace origin/main with the PR's target branch.
uv run --no-project --python 3.15.2 python .github/scripts/check_crate_versions.py origin/main HEAD

# Full release validation without uploading; the registry comes from Cargo.
just release-check [PACKAGES...]
```

UV supplies Python; no Python package installation or third-party dependencies
are needed. Full validation requires committed source, Rust 1.100.0,
and rustdoc nightly-2026-11-23. It installs the pinned API checker when needed.
For releases with assets, download the `release-asset-*` artifacts from CI for
the same commit. Extract each into `target/release-assets/<artifact-name>/`,
keeping its archive filename unchanged; validation places them in their final
locations. Local validation does not build these archives. Set
`RELEASE_BASE=parent-branch` for stacked work; otherwise the full check compares
against `origin/HEAD`.

## Configuration and credentials

The release registry comes from `package.publish` in Cargo.toml. To change it,
ask a maintainer to update the template's publish restrictions and regenerate.

`.github/release.toml` configures additional release settings.

```toml
# Optional documentation upload; docs are still checked when this is omitted.
[documentation]
provider = "kellnr" # The only supported documentation provider.
url = "https://registry.example" # API base URL, not the Cargo index URL.
```

Configure these secrets, uppercasing the registry name:

| Secret | Location | Access |
| --- | --- | --- |
| `CARGO_REGISTRIES_<REGISTRY>_TOKEN_READ` | Repository | Read-only registry access |
| `CARGO_REGISTRIES_<REGISTRY>_TOKEN_PUBLISH` | `crate-publishing` environment | Publish access for the intended crates |
| `ASSET_PUBLISH_ACCESS_KEY_ID`, `ASSET_PUBLISH_SECRET_ACCESS_KEY` | Same environment, when using `zs_asset_loader` | Write access restricted to the asset bucket |

Restrict the `crate-publishing` environment to the default branch. For crates.io,
use `CARGO_REGISTRY_TOKEN_READ` and `CARGO_REGISTRY_TOKEN_PUBLISH` instead.
Local checks use normal Cargo credentials or its token environment variable.

The Cargo write token is used for crate/docs publication. Uploader preparation
runs afterward with only read-only registry credentials; upload commands receive
storage secrets without Cargo or GitHub write tokens. A separate completion job
alone receives GitHub `contents: write` and runs no project code.

## Standalone assets

Use `[[assets]]` to publish binaries or bundles through an uploader. With the
built-in provider, no build/upload command configuration is needed:

```toml
[asset_publishing]
provider = "zs_asset_loader"
version = "0.1.3" # Published zs_asset_loader_cli version to use.

[[assets]]
name = "my-tool"
package = "my_cli"
binary = "my-tool" # Optional; defaults to the package name.

[[assets]]
name = "script-tool"
version = "1.0.0"
script = "scripts/build-tool.sh"
```

Choose one build type per asset:

| Field | Build | Asset version |
| --- | --- | --- |
| `package` | Workspace Rust executable, built with `--locked --release` | Package's stable `major.minor.patch` in `Cargo.toml`, including inherited versions |
| `script` | Self-contained Bash recipe, packaged by `zs_asset_loader` | Explicit stable `major.minor.patch` |
| `command` | Custom-provider build command | Explicit stable `major.minor.patch` |

Bash recipes receive a temporary output directory as `$1`. Build and smoke-test
there, leaving only executable/support files for packaging. Linux recipes run in
pinned containers; macOS recipes run directly. They run outside the repository,
so fetch pinned sources rather than relying on adjacent files.

The provider downloads the pinned `zs_asset_loader_cli` from the configured Cargo
registry into `target/release-tools/`. It uses that version for recipe builds and
uploads. The CLI's bucket is shared across projects, so use a project-prefixed
asset name. Asset names do not select a storage destination.

### Using the CLI outside release jobs

With Cargo and UV installed and read credentials configured for the `zs` registry:

```sh
uv run --no-project --python 3.15.2 python .github/scripts/bootstrap_zs_asset_loader_cli.py \
  --registry zs --version 0.1.3 --destination target/tools/zs_asset_loader_cli
target/tools/zs_asset_loader_cli --help
```

The command installs the requested version and reuses an existing installation
when `--version` matches. The bootstrap script can be copied and run on its own.

### Targets, output, and version selection

Defaults are `glibc-x86_64` and `glibc-arm64`. An explicit `targets` list replaces
them; also supported are `mac-arm64`, `musl-x86_64`, and `musl-arm64`.
Each target uses a matching native CPU. Rust glibc/macOS builds run on the runner;
Rust musl builds use a pinned Alpine container.

Standalone archives are `target/asset-releases/<name>/<target>.tar.zst`. Rust
archives contain the executable under its binary name. Assets can be released
independently of publishing their Cargo packages.

CI selects new assets and changed versions. Editing recipes, source, tools, or
targets without bumping the asset version does not select another release.
Consumer pins are separate: update them only after all required targets publish.
Failed releases remain pending for a later successful run.

### Embedded executables

Use `[[embedded_binaries]]` only for executables shipped **inside a Cargo registry
package**, such as the asset-loader CLI's bootstrap archives. Set `package` and
optionally `binary` and `targets`. The package must be publishable to the configured
registry and include `dist/` beside its `Cargo.toml`.

CI places `app-<target>.tar.zst` there, containing `app-<target>`, and checks those
exact bytes are present in the `.crate` archive. The package version is also the
binary version; there is no separate upload command.

### Custom uploaders

Use `provider = "custom"` with `prepare_command` and `secrets` in
`[asset_publishing]`, plus `publish_command` on each asset. Build with `package`
or `command`; `script` is specific to `zs_asset_loader`.

Custom build commands receive the pinned Rust toolchain; install other required
tools in the command. Commands run from the repository root. Builds receive
`RELEASE_TARGET`,
`RELEASE_VERSION`, and `RELEASE_DIRECTORY` and must produce `<target>.tar.zst`
in that directory. Uploads receive `RELEASE_ASSET`, `RELEASE_VERSION`, and
`RELEASE_DIRECTORY`. For example, `secrets = ["KEY"]` exposes the environment
secret `ASSET_PUBLISH_KEY` only to uploads. Uploaders must support retries without
replacing published objects. Archive hashes are verified between validation and
publication; storage atomicity is the uploader's responsibility.

## CI and recovery

Validation verifies the commit, package identities, archive hashes, API
baselines, and documentation builds (plus ZIPs when uploads are configured).
API checks run alongside package/docs builds. The final release check joins their
results; mismatched baselines require **Re-run all jobs** in GitHub Actions.
Re-running only failed jobs reuses the same mismatched worker results. Published
embedded dependencies can still need archives for local API/docs builds.

Publishing recovers outstanding work since the `automation/crate-release` branch.
Without that marker, it checks every publishable crate. Changing the Cargo registry
or documentation destination also triggers a full crate pass. `Validate` mode
checks the incoming change range without a publication marker.

Crate, documentation, and asset publication share a lock. A run must still be the
current default-branch head when publication starts; once admitted, it finishes
uninterrupted and skips already-published crate versions. Only complete success
advances the marker. Older completion jobs cannot move it backward. Allow the
completion job to update that branch; do not edit or delete it manually.

- **Retry:** rerun the latest default-branch run; superseded runs skip publication.
  Use **Re-run failed jobs** while artifacts remain available, otherwise **Re-run
  all jobs**. A fresh run or later merge retries eligible publication work.
  There is no scheduled retry.
- **Artifacts:** retained for 30 days; native builds can be reused within the same
  workflow run, not between PR and default-branch runs.
- **Partial uploads:** documentation uploads are repeatable but not atomic; asset
  platforms may also become visible separately. Failures leave the marker unchanged.
- **Marker failure:** rerun the failed completion job to retry only that update.
  Rewritten/diverged history needs reconciliation before another release.

## Editing generated files

Edit manifests, release exceptions, and optional `.github/release.toml` settings
in this repository. The release registry is inferred from Cargo publish restrictions;
there is no separate registry setting to maintain in the release configuration.
Regenerate after changing the crate templates' publish restrictions, uploader provider,
or custom preparation commands/secret names. Asset entries and targets are read
at runtime and need no workflow edits or regeneration.

Generated scripts, workflow sections, and this managed guide come from the
repository template. Ask a maintainer to change and regenerate them before merging;
keep project-specific notes outside managed blocks. The committed files suffice
to run and diagnose releases without access to the generator.
<!-- AUTOBLOCK END: CRATE-VERSION-USAGE -->
