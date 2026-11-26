# AUTOFILE
# Key: rust.native-assets
# Generated file. Update through the repository template.
"""One native-archive handoff for Cargo binaries and standalone asset releases.

The workflow downloads opaque artifacts; this module owns their names, placement,
and integrity checks using the project configuration from the release plan.
"""

import argparse
import os
import json
import shlex
import subprocess
import tarfile
import hashlib
from pathlib import Path
import shutil
import re

import asset_releases
from asset_build_config import RUST_BUILD, TARGETS
from check_crate_versions import packages as workspace_packages


DOWNLOADS = Path('target/release-assets')
EMBEDDED_DIRECTORY = Path('dist')


def embedded_directory(manifest_path):
    """Bootstrap archives always live in dist beside their owning Cargo manifest."""
    return str((Path(manifest_path).absolute().parent / EMBEDDED_DIRECTORY).relative_to(Path.cwd()))


def configured_paths(config):
    """All allowed generated archives, including work not selected by this run."""
    paths = set()
    manifests = workspace_packages('HEAD') if config.get('embedded_binaries') else {}
    for embedded, definitions in ((True, config.get('embedded_binaries', [])), (False, config.get('assets', []))):
        for asset in definitions:
            if embedded and asset['package'] not in manifests:
                raise ValueError(f'Unknown embedded package: {asset["package"]}')
            directory = embedded_directory(manifests[asset['package']][0]) if embedded else asset_releases.output_directory(asset['name'])
            paths.update(str(Path(directory) / target['file'])
                         for target in asset_releases.targets(asset, embedded))
    return paths


def builds(release):
    """Yield each selected build definition with the state that stores its hashes."""
    # Published local dependencies can still need archives for API and docs builds.
    packages = {p['name']: p for p in release['packages']}
    for asset in release['config'].get('embedded_binaries', []):
        if asset['package'] in packages:
            package = packages[asset['package']]
            yield asset['package'], {**asset, 'embedded': True,
                                     'directory': embedded_directory(package['manifest_path']),
                                     'targets': asset_releases.targets(asset, embedded=True)}, package
    for asset, state in asset_releases.definitions(release):
        yield 'standalone-' + asset['name'], {**asset, 'embedded': False}, state


def build_rust_binary(*, package, binary, directory, target, filename, entry_name):
    """Build one native executable and preserve the app-<platform> archive contract."""
    host = next(line.removeprefix('host: ') for line in
                subprocess.check_output(['rustc', '-vV'], text=True).splitlines()
                if line.startswith('host: '))
    triple = TARGETS.get(target, {}).get('triple')
    musl = target.startswith('musl-')
    required_host = triple.replace('-musl', '-gnu') if musl and triple else triple
    if required_host != host:
        raise ValueError(f'Native target {target} does not match Rust host {host}')
    command = ['cargo', 'build', '--locked', '--release', '--package', package,
               '--bin', binary, '--target', triple, '--message-format=json-render-diagnostics']
    if musl:
        # Build against pinned musl userspace on a matching Linux CPU. Keep Cargo's
        # source caches and target directory reusable without mounting host credentials.
        root = Path.cwd()
        cargo_home = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo'))
        docker = ['docker', 'run', '--rm', '--platform',
                  'linux/arm64' if target.endswith('arm64') else 'linux/amd64',
                  '--user', f'{os.getuid()}:{os.getgid()}',
                  '--env', f"RUSTUP_TOOLCHAIN={RUST_BUILD['compiler']}",
                  '--volume', f'{root}:{root}', '--workdir', str(root)]
        for cache in ('registry', 'git'):
            directory_path = cargo_home / cache
            directory_path.mkdir(parents=True, exist_ok=True)
            docker.extend(['--volume', f'{directory_path}:/usr/local/cargo/{cache}'])
        for name in os.environ:
            if re.fullmatch(r'CARGO_(REGISTRY|REGISTRIES_[A-Z0-9_]+)_(TOKEN|CREDENTIAL_PROVIDER|INDEX)', name):
                docker.extend(['--env', name])
        command = docker + [RUST_BUILD['musl_image']] + command
    output = subprocess.check_output(command, text=True)
    # Cargo reports the actual executable path, including custom target directories.
    binaries = [Path(event['executable']) for line in output.splitlines()
                if (event := json.loads(line)).get('reason') == 'compiler-artifact'
                and event.get('executable') and event['target']['name'] == binary]
    if len(binaries) != 1:
        raise ValueError(f'Expected one executable for {package}, got {len(binaries)}')
    destination = asset_releases.relative_path(directory) / asset_releases.relative_path(filename)
    destination.parent.mkdir(parents=True, exist_ok=True)
    # Python's standard library supplies Zstandard; no extra packaging tool is installed.
    with tarfile.open(destination, 'w:zst') as archive:
        archive.add(binaries[0], arcname=entry_name)


def matrix(release, existing=()):
    jobs = []
    seen = set()
    for name, asset, state in builds(release):
        rust_binary = 'package' in asset
        for target in asset['targets']:
            artifact = f"release-asset-{name}-{target['id']}"
            if not re.fullmatch(r'[a-zA-Z0-9_-]+', artifact) or artifact in seen:
                raise ValueError(f'Invalid or duplicate native artifact name: {artifact}')
            seen.add(artifact)
            if artifact in existing:
                continue
            command = asset.get('command')
            if rust_binary:
                binary = asset.get('binary', asset['package'])
                entry_name = f"app-{target['id']}" if asset['embedded'] else binary
                command = shlex.join([
                    'uv', 'run', '--no-project', '--python', '3.15.2', 'python',
                    '.github/scripts/native_assets.py', asset['package'], binary,
                    asset['directory'], target['id'], target['file'], entry_name,
                ])
            jobs.append(dict(target, package=name, artifact=artifact,
                             needs_python=rust_binary or 'script' in asset,
                             command=command, directory=asset['directory'],
                             version=asset.get('version', state.get('version', ''))))
    return jobs


def place(release):
    """Assemble CI downloads; local checks already have archives in their destinations."""
    if not DOWNLOADS.exists():
        return
    for job in matrix(release):
        source_dir = DOWNLOADS / job['artifact']
        source = source_dir / Path(job['file']).name
        if source.is_symlink() or set(source_dir.rglob('*')) != {source} or not source.is_file():
            raise ValueError(f"Missing or unexpected files in CI artifact: {job['artifact']}")
        destination = asset_releases.relative_path(job['directory']) / asset_releases.relative_path(job['file'])
        if destination.is_symlink():
            raise ValueError(f'Asset destination is a symlink: {destination}')
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)


def hashes(asset):
    directory = asset_releases.relative_path(asset['directory'])
    expected = {directory / asset_releases.relative_path(target['file']) for target in asset['targets']}
    actual = {p for p in directory.rglob('*') if p.is_file() or p.is_symlink()}
    if actual != expected:
        raise ValueError(f'Unexpected or missing files in asset directory: {directory}')
    result = {}
    for path in sorted(expected):
        if path.is_symlink() or not path.is_file() or not path.stat().st_size:
            raise ValueError(f'Missing or invalid asset archive: {path}')
        with path.open('rb') as stream:
            result[str(path)] = hashlib.file_digest(stream, 'sha256').hexdigest()
    return result


def check_embedded_packages(release):
    """Verify embedded archives in the just-packaged crates."""
    target_directory = None
    for name, asset, package in builds(release):
        if not asset['embedded']:
            continue
        if target_directory is None:
            # Resolve Cargo's output directory only when a new embedded package needs inspection.
            metadata = json.loads(subprocess.check_output(
                ['cargo', 'metadata', '--format-version', '1', '--no-deps', '--locked'], text=True))
            target_directory = Path(metadata['target_directory'])
        archive = target_directory / 'package' / f"{name}-{package['version']}.crate"
        with tarfile.open(archive, 'r:gz') as contents:
            for target in asset['targets']:
                relative = EMBEDDED_DIRECTORY / target['file']
                member_name = f"{name}-{package['version']}/{relative.as_posix()}"
                try:
                    member = contents.getmember(member_name)
                except KeyError as error:
                    raise ValueError(f'Cargo package {name} omits embedded archive {relative}; check include/exclude') from error
                if not member.isfile():
                    raise ValueError(f'Embedded archive is not a regular file: {member_name}')
                with contents.extractfile(member) as stream:
                    digest = hashlib.file_digest(stream, 'sha256').hexdigest()
                key = str(Path(asset['directory']) / target['file'])
                if digest != package['native_asset_hashes'][key]:
                    raise ValueError(f'Packaged embedded archive differs from validated build: {member_name}')


def validate(release):
    for _, asset, state in builds(release):
        state['native_asset_hashes'] = hashes(asset)


def verify(release):
    # Preflight all archives before the first registry or storage write.
    for name, asset, state in builds(release):
        if hashes(asset) != state.get('native_asset_hashes'):
            raise ValueError(f'Release assets changed after validation: {name}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description='Build a native Rust release archive')
    for argument in ('package', 'binary', 'directory', 'target', 'filename', 'entry_name'):
        parser.add_argument(argument)
    args = parser.parse_args()
    build_rust_binary(**vars(args))
