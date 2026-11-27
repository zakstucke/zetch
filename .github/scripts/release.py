# AUTOFILE
# Key: rust.crate-release-runner
# Generated file. Update through the repository template.
"""Validate and publish workspace releases using the same checks locally and in CI.

Planning is read-only. CI validates with read-only credentials, then publishes on
a separate protected runner. Local checks run trusted code under your account.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from functools import cache
from time import monotonic
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tomllib
import zipfile

from urllib.request import Request, urlopen

import release_exceptions
import release_checkpoint
import asset_releases
import native_assets
from release_config import load_config, registry_from_packages

from check_crate_versions import check, check_workspace_versions, crate_changes, git, packages
from published_crate import published_info
from version_policy import compatible_upgrade, version_key


CONFIG = Path('.github/release.toml')
PLAN = Path('target/release-plan.json')
API_RESULTS = Path('target/release-api-checks.json')


@contextmanager
def phase(label):
    """Expose expensive phases and their elapsed time in local and hosted logs."""
    start = monotonic()
    print(f'::group::{label}', flush=True)
    try:
        yield
    finally:
        print(f'{label}: {monotonic() - start:.1f}s', flush=True)
        print('::endgroup::', flush=True)


def run(*args, **kwargs):
    """Let tool failures stop the release; only known policy results are overridable."""
    return subprocess.run(args, check=True, text=True, **kwargs)


def output(*args):
    # Capture data, but leave diagnostic stderr visible when a tool fails.
    return run(*args, stdout=subprocess.PIPE).stdout.strip()


def save_plan(release):
    PLAN.write_text(json.dumps(release, indent=2) + '\n')


def docs_archive(package):
    return Path('target/release-docs-archives') / f"{package['name']}-{package['version']}.zip"


def documentation_config(config):
    """Documentation uploads use an explicit provider, independent of Cargo's registry URL."""
    if 'documentation' not in config:
        return None
    documentation = config['documentation']
    if not isinstance(documentation, dict):
        raise ValueError('documentation must contain provider and url')
    provider = documentation.get('provider')
    if provider != 'kellnr':
        raise ValueError(f'Unsupported documentation provider: {provider}. Supported: kellnr')
    url = documentation.get('url')
    if not isinstance(url, str) or not url.strip():
        raise ValueError('Kellnr documentation requires a non-empty url')
    return documentation


def exceptions():
    path = Path(release_exceptions.PATH)
    policies, _ = release_exceptions.parse(path.read_text() if path.exists() else '')
    return policies


def policy_failure(package, check_name, message, overrides):
    reason = overrides.get((package['name'], package['version'], check_name))
    if reason is None:
        raise ValueError(message)
    print(f"EXCEPTION: {message}; approved reason: {reason}", flush=True)


def dependency_policy(package, info, manifest, overrides):
    """Check only inherited runtime/build requirements against published dependencies."""
    if not info or info.version != package['version']:
        return
    for table in (manifest, *manifest.get('target', {}).values()):
        for kind in ('dependencies', 'build-dependencies'):
            for alias, dependency in table.get(kind, {}).items():
                # packages() marks inherited declarations as [workspace, local].
                # Resolve renamed dependencies by package name, as Cargo info does.
                if not isinstance(dependency, list):
                    continue
                inherited = dependency[0]
                spec = {'version': inherited} if isinstance(inherited, str) else inherited
                name = spec.get('package', alias)
                current = spec.get('version')
                previous = info.dependencies.get((kind, name), [])
                if current is not None and previous and not any(compatible_upgrade(old, current) for old in previous):
                    policy_failure(package, 'dependency-policy',
                                   f"{package['name']} needs a bump: {name} {previous} -> {current}",
                                   overrides)


def registry_token(registry):
    """Use CI's scoped environment token, or Cargo's normal local token files."""
    name = 'CARGO_REGISTRY_TOKEN' if registry == 'crates-io' else f'CARGO_REGISTRIES_{registry.upper()}_TOKEN'
    if token := os.environ.get(name):
        return token
    home = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo'))
    for file in ('credentials.toml', 'config.toml'):
        if (home / file).exists():
            settings = tomllib.loads((home / file).read_text())
            settings = settings.get('registry', {}) if registry == 'crates-io' else settings.get('registries', {}).get(registry, {})
            if token := settings.get('token'):
                return token
    raise ValueError(f'Set {name} or configure Cargo token credentials')


def clean_source(config):
    # Generated assets may be untracked, but release commands must never rewrite tracked source.
    run('git', 'diff', '--quiet', 'HEAD', '--')
    generated = native_assets.configured_paths(config)
    untracked = set(output('git', 'ls-files', '--others', '--exclude-standard', '-z').split('\0')) - {''}
    if untracked - generated:
        raise ValueError(f'Commit source files before releasing: {sorted(untracked - generated)}')
    return output('git', 'rev-parse', 'HEAD')


def dependency_closure(names, by_name):
    """Local dependencies required to build the selected workspace packages."""
    chosen = set(names)
    remaining = list(chosen)
    while remaining:
        for dependency in by_name[remaining.pop()]['dependencies']:
            name = dependency['name']
            if dependency.get('path') and name in by_name and name not in chosen:
                chosen.add(name)
                remaining.append(name)
    return chosen


def publication_packages(release):
    """Select packages explicitly authorized for crate and documentation uploads."""
    return [p for p in release['packages'] if p['publish_allowed'] is True]


def verified_packages(release):
    """Unpublished versions, verified together so they resolve each other locally.

    Published versions are never repackaged: Cargo would use the local copy in place
    of the registry archive and fail on the checksum mismatch. They are never
    uploaded, and workspace CI still builds them.
    """
    return [p for p in release['packages'] if not p['already_published_to_registry']]


def verify_packages(release, packages):
    with phase('Package and verify: ' + ', '.join(p['name'] for p in packages)):
        run('cargo', 'package', '--registry', release['config']['registry'], '--all-features', '--allow-dirty',
            *(arg for p in packages for arg in ('--package', p['name'])))
        native_assets.check_embedded_packages({**release, 'packages': packages})


def plan(config, selected=(), base=None, checkpoint=False):
    documentation = documentation_config(config)
    asset_releases.configured(config)
    revision = clean_source(config)
    # Pushes/PRs supply their base; without one, compare the commit's first parent.
    # Selection comes from Git, so publication and expired artifacts cannot erase docs work.
    if base:
        base = git('merge-base', base, revision).strip()
    else:
        parents = git('rev-list', '--parents', '-n', '1', revision).split()
        base = parents[1] if len(parents) > 1 else None
    if base:
        if check(base, 'HEAD'):
            raise ValueError('Crate version checks failed')
    elif check_workspace_versions('HEAD', packages('HEAD')):
        raise ValueError('Workspace versions are not synchronized')
    metadata = json.loads(output('cargo', 'metadata', '--format-version', '1', '--no-deps', '--locked'))
    members = set(metadata['workspace_members'])
    registry = registry_from_packages(p for p in metadata['packages'] if p['id'] in members)
    if registry != config['registry']:
        raise ValueError('Release registry differs from Cargo publish restrictions')
    candidates = [p for p in metadata['packages'] if p['id'] in members
                  and (p['publish'] is None or registry in p['publish'])]
    embedded = {a['package'] for a in config.get('embedded_binaries', [])}
    invalid_embedded = embedded - {p['name'] for p in candidates}
    if invalid_embedded:
        raise ValueError(f'Embedded packages must exist and be publishable to {registry}: {sorted(invalid_embedded)}')
    unknown = set(selected) - {p['name'] for p in candidates}
    if unknown:
        raise ValueError(f'Packages not publishable to {registry}: {sorted(unknown)}')
    manifests = packages('HEAD')
    # Keep Cargo's release candidates within the version checker's declared scope.
    undeclared = sorted({p['name'] for p in candidates} - manifests.keys())
    if undeclared:
        raise ValueError('Add publishable crates to workspace.members explicitly or with a matching glob: '
                         + ', '.join(undeclared))
    if checkpoint and selected:
        raise ValueError('Checkpoint releases must cover the whole workspace, not selected packages')
    completed = release_checkpoint.read() if checkpoint else base
    # Version policy compares the incoming change; release selection covers all
    # outstanding changes, including failed or superseded earlier runs.
    # Frozen PR checkouts may predate the current marker. Their common history
    # is sufficient for validation; publication separately requires the current head.
    selection_base = git('merge-base', completed, revision).strip() if checkpoint and completed else completed
    standalone = asset_releases.select(config, selection_base) if not selected else []
    before = packages(selection_base) if selection_base else {}
    validation_only = set()
    validation_base = selection_base or base
    if validation_base and not selected:
        validation_before = before if selection_base else packages(validation_base)
        changes = crate_changes(validation_base, revision, validation_before, manifests)
        for name in changes.keys() & validation_before.keys() & manifests.keys():
            _, previous = validation_before[name]
            _, current = manifests[name]
            if previous['package']['version'] == current['package']['version']:
                validation_only.add(name)
    if checkpoint and completed:
        previous_config = load_config(completed)
        cargo_config = lambda c: {k: v for k, v in c.items() if k not in ('assets', 'asset_publishing')}
        if cargo_config(previous_config) != cargo_config(config):
            before = {}  # A new registry or documentation destination needs a full pass.
    chosen = set(selected) if selected else {
        p['name'] for p in candidates
        if p['name'] not in before or before[p['name']][1]['package']['version'] != p['version']
    }
    # Include dependencies independently of registry state to retain docs retries.
    # Waived versions already on the registry cannot regain docs upload permission in a fresh plan.
    by_name = {p['name']: p for p in candidates}
    # Only workspace crates eligible for release participate in validation.
    validation_only &= by_name.keys()
    publishable = dependency_closure(chosen, by_name)
    chosen = dependency_closure(chosen | validation_only, by_name)
    overrides = exceptions()
    archive_dependent = archive_dependents(metadata['packages'], config)

    def inspect(package):
        info = published_info(registry, package['name'])
        dependency_policy(package, info, manifests[package['name']][1], overrides)
        latest = info.version if info else None
        if package['name'] not in chosen:
            return None
        exact = info if latest == package['version'] else published_info(registry, f"{package['name']}@{package['version']}")
        exists = exact is not None
        # A waiver must not block an unpublished version independently selected
        # for publication (recovery, registry migration, or a required dependency).
        publish_allowed = package['name'] in publishable and (
            package['name'] not in validation_only or not exists)
        if publish_allowed and not exists and latest and version_key(package['version']) <= version_key(latest):
            raise ValueError(f"{package['name']} {package['version']} is not newer than published {latest}")
        docs = any(t['doc'] for t in package['targets'])
        # Keep embedded local dependencies even after publication: consumers and
        # documentation builds can still need their archives on the clean runner.
        if publish_allowed and exists and (documentation is None or not docs) and package['name'] not in embedded:
            return None
        baseline = package['version'] if not publish_allowed and exists else latest
        return {**package, 'baseline': baseline, 'already_published_to_registry': exists, 'docs': bool(docs),
                'publish_allowed': publish_allowed,
                'api_requires_archives': package['name'] in archive_dependent}

    with ThreadPoolExecutor(max_workers=4) as pool:
        releases = [p for p in pool.map(inspect, candidates) if p is not None]
    result = {'revision': revision, 'config': config, 'packages': releases, 'asset_releases': standalone, 'validated': False}
    if checkpoint:
        result['checkpoint'] = completed
    PLAN.parent.mkdir(parents=True, exist_ok=True)
    save_plan(result)
    print('Validation plan: ' + (', '.join(
        f"{p['name']} {p['version']}" + ("" if p['publish_allowed'] else " (validation only)")
        for p in releases) or 'no crates to validate'))
    return result


def check_package_identities(release):
    """Both runners verify package names, versions, and registry eligibility against source."""
    current = packages('HEAD')
    for package in release['packages']:
        if type(package.get('publish_allowed')) is not bool:
            raise ValueError('Release plan lacks explicit publication permission; replan')
        entry = current.get(package['name'])
        if entry is None or entry[1]['package']['version'] != package['version']:
            raise ValueError('Release artifact contains an unexpected package or version')
        targets = entry[1]['package'].get('publish', True)
        if targets is False or (isinstance(targets, list) and release['config']['registry'] not in targets):
            raise ValueError('Release artifact contains a package not intended for this registry')


def check_docs_archive(package):
    """Read the actual upload ZIP and require the documentation Cargo was asked to build."""
    path = docs_archive(package)
    expected = {f"doc/{target['name'].replace('-', '_')}/index.html"
                for target in package['targets'] if target['doc']}
    try:
        with zipfile.ZipFile(path) as archive:
            corrupt = archive.testzip()
            if corrupt:
                raise ValueError(f'Corrupt documentation entry: {corrupt}')
            missing = expected - set(archive.namelist())
            if missing:
                raise ValueError(f'Missing documentation pages: {sorted(missing)}')
    except (OSError, ValueError, zipfile.BadZipFile) as error:
        raise ValueError(f'Invalid documentation archive {path}: {error}') from error


def refresh_packages(release):
    if not release['packages']:
        return
    # Rustup may install components from rust-toolchain.toml on first Cargo use.
    # Complete that setup before concurrent lookups touch the same downloads.
    run('cargo', '--version')
    # Another job may already have published some crates before a docs upload failed.
    def refresh(package):
        package['already_published_to_registry'] = published_info(release['config']['registry'], f"{package['name']}@{package['version']}") is not None
        if not package['publish_allowed'] and package['already_published_to_registry']:
            package['baseline'] = package['version']
        elif not package['already_published_to_registry']:
            # A different release may have landed since this plan was made. Revalidate
            # against that baseline before creating a fresh validated bundle.
            latest = published_info(release['config']['registry'], package['name'])
            package['baseline'] = latest.version if latest else None
            if package['publish_allowed'] and package['baseline'] and version_key(package['version']) <= version_key(package['baseline']):
                raise ValueError(f"Release version is no longer newer: {package['name']} {package['version']}")
    with ThreadPoolExecutor(max_workers=4) as pool:
        list(pool.map(refresh, release['packages']))


def archive_dependents(packages, config):
    """Resolve prerequisites before published packages are filtered out of the plan."""
    blocked = {asset['package'] for asset in config.get('embedded_binaries', [])}
    # A library can depend on a package whose build needs embedded executables.
    # Conservatively include all dependency kinds rather than guess active features.
    while True:
        dependent = {p['name'] for p in packages
                     if any(d['name'] in blocked for d in p['dependencies'])}
        expanded = blocked | dependent
        if expanded == blocked:
            break
        blocked = expanded
    return blocked


def api_packages(release, *, early=False):
    """Keep archive-dependent APIs with packaging; other APIs overlap asset builds."""
    return [p for p in release['packages'] if (not p['already_published_to_registry'] or not p['publish_allowed']) and p['baseline']
            and any('lib' in t['kind'] or 'proc-macro' in t['kind'] for t in p['targets'])
            and (not early or not p['api_requires_archives'])]


def api_identity(package):
    return {key: package[key] for key in ('name', 'version', 'baseline', 'publish_allowed')}


def workflow_output(name, value):
    """Expose cache admission separately from whether release validation passes."""
    if path := os.environ.get('GITHUB_OUTPUT'):
        with open(path, 'a') as output_file:
            output_file.write(f'{name}={value}\n')


def api_checker():
    suffix = '.exe' if os.name == 'nt' else ''
    return Path(f'target/release-api-tools/bin/cargo-semver-checks{suffix}').resolve()


@cache
def prepare_api_checker():
    """Install once, only when an API check is needed; Cargo reuses the pinned binary."""
    run('cargo', 'install', '--git', 'https://github.com/zakstucke/cargo-semver-checks.git',
        '--rev', '91ba462890a50bdd0600c0cee3045a1c4526d708', '--locked',
        '--root', str(Path('target/release-api-tools').resolve()), 'cargo-semver-checks')
    workflow_output('checker_ready', 'true')


def api_build_environment():
    # Share dependency artifacts, never rustdoc output: current and baseline JSON
    # must remain in the checker's separate target directories.
    return {**os.environ, 'CARGO_BUILD_BUILD_DIR': str(Path('target/release-api-build').resolve())}


def check_api(package, overrides):
    workflow_output('api_cache_safe', 'false')
    prepare_api_checker()
    with phase(f"API compatibility: {package['name']} {package['baseline']} -> {package['version']}"):
        # The pinned checker reserves 100 for completed API incompatibility checks.
        release_type = (['--release-type', 'patch']
                        if not package['publish_allowed'] and package['baseline'] == package['version'] else [])
        status = subprocess.run([str(api_checker()), 'semver-checks', '--package', package['name'],
                                 '--baseline-version', package['baseline'], '--all-features', *release_type],
                                env=api_build_environment()).returncode
        if status in (0, 100):
            workflow_output('api_cache_safe', 'true')
        if status == 100:
            policy_failure(package, 'api-compatibility', f"Incompatible API: {package['name']}", overrides)
        elif status:
            raise RuntimeError(f"API check failed for {package['name']} (exit {status})")


def check_apis(release):
    """Check APIs sequentially on one runner and hand off exact checked baselines."""
    workflow_output('api_cache_safe', 'true')
    if clean_source(release['config']) != release['revision']:
        raise ValueError('Release plan belongs to a different commit')
    check_package_identities(release)
    with phase('Refresh API baselines'):
        refresh_packages({**release, 'packages': api_packages(release, early=True)})
    overrides = exceptions()
    checks = []
    for package in api_packages(release, early=True):
        check_api(package, overrides)
        checks.append(api_identity(package))
    clean_source(release['config'])
    API_RESULTS.write_text(json.dumps({'revision': release['revision'], 'checks': checks}) + '\n')


def validate(release, *, parallel_apis=False):
    workflow_output('api_cache_safe', 'true')
    documentation = documentation_config(release['config'])
    release['validated'] = False
    release['packages_validated'] = False
    save_plan(release)
    native_assets.place(release)
    if clean_source(release['config']) != release['revision']:
        raise ValueError('Release plan belongs to a different commit')
    check_package_identities(release)
    config = release['config']
    overrides = exceptions()
    with phase('Refresh registry baselines'):
        refresh_packages(release)
    verified = verified_packages(release)
    native_assets.validate(release)
    for package in api_packages(release):
        if not parallel_apis or package['api_requires_archives']:
            check_api(package, overrides)
    clean_source(config)

    # Cargo uses separate targets for package verification and nightly docs.
    # Finish registry/toolchain setup first, and join both before admitting the plan.
    with ThreadPoolExecutor(max_workers=1) as pool:
        verification = pool.submit(verify_packages, release, verified) if verified else None
        with phase('Build and archive documentation'):
            for package in release['packages']:
                if not package['docs']:
                    continue
                target = Path('target/release-docs')
                # Share compiled dependencies, but give each upload only this crate's documentation.
                shutil.rmtree(target / 'doc', ignore_errors=True)
                run('cargo', '+nightly-2026-11-24', 'doc', '--package', package['name'], '--no-deps',
                    '--all-features', '--target-dir', str(target))
                # Building docs is a release check even without an upload provider.
                if documentation is None or not package['publish_allowed']:
                    continue
                archive = docs_archive(package)
                archive.parent.mkdir(parents=True, exist_ok=True)
                shutil.make_archive(str(archive.with_suffix('')), 'zip', target, 'doc')
                check_docs_archive(package)
        if verification is not None:
            verification.result()
    clean_source(config)
    release['packages_validated'] = True
    release['validated'] = not parallel_apis
    save_plan(release)


def finalize(release):
    """Join independent package and API checks before admitting publication."""
    release['validated'] = False
    save_plan(release)
    if not release.get('packages_validated'):
        raise ValueError('Validate release packages before finalizing')
    if clean_source(release['config']) != release['revision']:
        raise ValueError('Release plan belongs to a different commit')
    check_package_identities(release)
    required = api_packages(release, early=True)
    if required:
        if not API_RESULTS.is_file():
            raise ValueError('Missing API results; re-run all jobs')
        results = json.loads(API_RESULTS.read_text())
        if results['revision'] != release['revision']:
            raise ValueError('API results belong to a different commit; re-run all jobs')
        for package in required:
            if api_identity(package) not in results['checks']:
                raise ValueError(f"Missing matching API check for {package['name']}; baseline or check coverage changed during validation; re-run all jobs")
    release['validated'] = True
    save_plan(release)


def check_publication(release, checkpoint):
    """Verify the handoff belongs to this committed source and publication mode."""
    documentation_config(release['config'])
    # CI chooses recovery mode; a downloaded plan cannot disable its publication gate.
    if checkpoint != ('checkpoint' in release):
        raise ValueError('Release artifact checkpoint mode differs from publication mode')
    if not release['validated'] or clean_source(release['config']) != release['revision']:
        raise ValueError('Validate this commit before publishing')
    config = release['config']
    # Artifacts are data from a build runner. They must not choose a credential
    # destination or package identity for the fresh, privileged publisher.
    if load_config() != config:
        raise ValueError('Release artifact configuration differs from committed configuration')
    check_package_identities(release)
    return config


def publish(release, *, checkpoint=False):
    """Publish crates/docs before any project uploader setup can modify this runner."""
    config = check_publication(release, checkpoint)
    documentation = documentation_config(config)
    if checkpoint and not release_checkpoint.can_publish(release['revision'], release['checkpoint']):
        return
    native_assets.place(release)
    publishable = publication_packages(release)
    if not publishable and not release.get('asset_releases'):
        print('Nothing to publish')
        return
    # Check every downloaded archive before the first irreversible registry write.
    for package in publishable:
        if documentation is not None and package['docs']:
            check_docs_archive(package)
    registry = config['registry']
    token = registry_token(registry) if publishable else None
    pending = []
    for package in publishable:
        # Recheck after validation, including on reruns after a partial publication.
        exact = published_info(registry, f"{package['name']}@{package['version']}")
        package['already_published_to_registry'] = exact is not None
        if exact is None:
            latest = published_info(registry, package['name'])
            if (latest.version if latest else None) != package['baseline']:
                raise ValueError(f"Registry baseline changed for {package['name']}; validate again")
            pending.extend(('--package', package['name']))
    native_assets.verify(release)
    if pending:
        # Cargo handles dependency order and waits for registry visibility between crates.
        run('cargo', 'publish', '--registry', registry, '--no-verify', '--allow-dirty', *pending)
    for package in publishable:
        if documentation is not None and package['docs']:
            archive = docs_archive(package)
            url = f"{documentation['url'].rstrip('/')}/api/v1/docs/{package['name']}/{package['version']}"
            # Upload failures stop publication; retry this plan to retain upload permissions.
            # Replanning can exclude a waived version that has now been published.
            with urlopen(Request(url, data=archive.read_bytes(), method='PUT',
                                 headers={'Authorization': token, 'Content-Type': 'application/zip'}), timeout=120):
                pass
    if release.get('asset_releases'):
        return True  # CI prepares/uploads assets next, without the Cargo publish token.
    return False


def publish_assets(release, *, checkpoint=False):
    """Finish asset uploads under the same publication lock."""
    credentials = {k: os.environ.pop(k) for k in list(os.environ) if k.startswith('ASSET_PUBLISH_')}
    check_publication(release, checkpoint)
    native_assets.verify(release)
    asset_releases.publish(release, credentials)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=('plan', 'check-apis', 'validate', 'finalize', 'publish', 'publish-assets', 'check'))
    parser.add_argument('--parallel-apis', action='store_true',
                        help='Defer independent APIs to check-apis; finalize must join both results')
    parser.add_argument('--registry')
    parser.add_argument('--base')
    parser.add_argument('--checkpoint', action='store_true',
                        help='Recover all work since the last completed CI release')
    parser.add_argument('packages', nargs='*')
    args = parser.parse_intermixed_args()
    if args.registry == 'crates.io':
        args.registry = 'crates-io'
    # Just passes its variadic package list as one safely quoted argument.
    selected = [name for arg in args.packages for name in arg.split()]
    config = load_config()
    if args.registry and config['registry'] != args.registry:
        raise ValueError('--registry must match Cargo publish restrictions')
    if args.command in ('plan', 'check'):
        if args.command == 'check' and not args.base:
            # Local feature branches compare to the remote default branch, just as
            # a PR does. Stacks can explicitly select their parent via RELEASE_BASE.
            args.base = os.environ.get('RELEASE_BASE') or output('git', 'symbolic-ref', 'refs/remotes/origin/HEAD')
        release = plan(config, selected, args.base, checkpoint=args.checkpoint)
        if args.command == 'plan':
            if path := os.environ.get('GITHUB_OUTPUT'):
                matrix = native_assets.matrix(release, json.loads(os.environ.get('RELEASE_ARTIFACTS', '[]')))
                with open(path, 'a') as out:
                    out.write(f"has_validation={str(bool(release['packages'] or release.get('asset_releases'))).lower()}\n")
                    out.write(f"has_publication={str(bool(publication_packages(release) or release.get('asset_releases'))).lower()}\n")
                    out.write(f"assets={json.dumps({'include': matrix})}\n")
                    out.write(f"has_archives={str(bool(native_assets.matrix(release))).lower()}\n")
                    out.write(f"has_assets={str(bool(matrix)).lower()}\n")
                    early_apis = api_packages(release, early=True)
                    out.write(f"has_api_checks={str(bool(early_apis)).lower()}\n")
            return
        # Local checks consume prepared archives, just like CI validation.
        validate(release)
    else:
        release = json.loads(PLAN.read_text())
        if args.command == 'check-apis':
            check_apis(release)
        elif args.command == 'validate':
            validate(release, parallel_apis=args.parallel_apis)
        elif args.command == 'finalize':
            finalize(release)
        elif args.command == 'publish-assets':
            publish_assets(release, checkpoint=args.checkpoint)
        else:
            assets = publish(release, checkpoint=args.checkpoint)
            if path := os.environ.get('GITHUB_OUTPUT'):
                with open(path, 'a') as out:
                    out.write(f'assets={str(bool(assets)).lower()}\n')
                    out.write(f'admitted={str(assets is not None).lower()}\n')


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        print(f'Release failed: {error}', file=sys.stderr)
        raise SystemExit(1)
