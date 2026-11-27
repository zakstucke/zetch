# AUTOFILE
# Key: rust.asset-release-runner
# Generated file. Update through the repository template.
"""Versioned standalone assets with provider-owned build and upload commands."""

import argparse
import os
from pathlib import Path
import re
import shlex
import subprocess
import tomllib

import bootstrap_zs_asset_loader_cli
from asset_build_config import DEFAULT_TARGETS, TARGETS
from check_crate_versions import packages
from release_config import load_config


def targets(asset, embedded=False):
    selected = asset.get('targets', DEFAULT_TARGETS)
    if not selected or any(not isinstance(t, str) or t not in TARGETS for t in selected):
        raise ValueError(f'Choose supported asset targets: {list(TARGETS)}')
    if len(set(selected)) != len(selected):
        raise ValueError('Duplicate asset target')
    return [dict(id=t, runner=TARGETS[t]['runner'], file=f"{'app-' if embedded else ''}{t}.tar.zst")
            for t in selected]


def publishing_provider(config):
    """Validate provider settings before planning any builds."""
    settings = config.get('asset_publishing')
    if settings is None:
        return None
    provider = settings.get('provider')
    allowed = {'provider'}
    if provider == 'custom':
        allowed |= {'prepare_command', 'secrets'}
        if not settings.get('prepare_command', '').strip() or not isinstance(settings.get('secrets'), list):
            raise ValueError('Custom asset publishing needs prepare_command and secrets')
    elif provider == 'zs_asset_loader':
        allowed.add('version')
        if not isinstance(settings.get('version'), str) or not re.fullmatch(
                r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)', settings['version']):
            raise ValueError('asset_publishing.version must be an exact stable version')
    else:
        raise ValueError(f'Unsupported asset publishing provider: {provider}')
    if set(settings) - allowed:
        raise ValueError(f'Unsupported settings for asset publishing provider {provider}')
    return provider


def configured(config):
    unknown = set(config) - {'registry', 'documentation', 'embedded_binaries', 'assets', 'asset_publishing'}
    if unknown:
        raise ValueError(f'Unknown release settings: {sorted(unknown)}')
    for embedded in config.get('embedded_binaries', []):
        if set(embedded) - {'package', 'binary', 'targets'}:
            raise ValueError('Embedded binaries accept package, binary, and targets')
        for key in ('package', 'binary'):
            if key in embedded and not re.fullmatch(r'[a-zA-Z0-9_-]+', embedded[key]):
                raise ValueError(f'Invalid embedded binary {key}')
        if not embedded.get('package'):
            raise ValueError('Embedded binary needs package')
        targets(embedded, embedded=True)
    assets = config.get('assets', [])
    provider = publishing_provider(config)
    if assets and provider is None:
        raise ValueError('assets require asset_publishing configuration')
    names = set()
    for asset in assets:
        unknown = set(asset) - {'name', 'package', 'binary', 'version', 'script', 'command', 'publish_command', 'targets'}
        if unknown:
            raise ValueError(f'Unknown asset settings: {sorted(unknown)}')
        name = asset['name']
        if not re.fullmatch(r'[a-zA-Z0-9_-]+', name) or name in names:
            raise ValueError(f'Invalid or duplicate asset name: {name}')
        names.add(name)
        rust = bool(asset.get('package'))
        if sum(bool(asset.get(key)) for key in ('package', 'script', 'command')) != 1:
            raise ValueError(f'Asset {name} needs exactly one of package, script, or command')
        if provider == 'zs_asset_loader':
            if 'command' in asset or 'publish_command' in asset:
                raise ValueError('zs_asset_loader owns asset commands; use package or script')
            if 'script' in asset:
                script = relative_path(asset['script'])
                if not script.is_file():
                    raise ValueError(f'Asset script does not exist: {script}')
        elif 'script' in asset or not asset.get('publish_command'):
            raise ValueError('Custom assets need publish_command and use package or command')
        if rust:
            if 'version' in asset:
                raise ValueError(f'Rust asset {name} inherits its Cargo version; remove version')
            if not re.fullmatch(r'[a-zA-Z0-9_-]+', asset['package']):
                raise ValueError(f'Invalid Rust package: {asset["package"]}')
            if not re.fullmatch(r'[a-zA-Z0-9_-]+', asset.get('binary', asset['package'])):
                raise ValueError(f'Invalid binary for {name}')
        elif 'binary' in asset or not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)', asset.get('version', '')):
            raise ValueError(f'Command asset {name} needs an explicit major.minor.patch version')
        targets(asset)
    return assets


def output_directory(name):
    """Builds and uploads share one internal staging path per standalone asset."""
    return f'target/asset-releases/{name}'


def resolved(asset, revision='HEAD'):
    """Derive build details without mutating the project-owned configuration."""
    result = {**asset, 'targets': targets(asset),
              'directory': output_directory(asset['name'])}
    if 'package' in asset:
        manifests = packages(revision)
        if asset['package'] not in manifests:
            raise ValueError(f'Unknown Rust asset package: {asset["package"]}')
        result['version'] = manifests[asset['package']][1]['package']['version']
        # The existing uploader identifies releases by stable major.minor.patch.
        if not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)', result['version']):
            raise ValueError('Rust asset publication requires a stable Cargo version')
    return result


def relative_path(value):
    path = Path(value)
    if path.is_absolute() or '..' in path.parts or not path.parts:
        raise ValueError(f'Expected a repository-relative path: {value}')
    return path


def select(config, base):
    assets = configured(config)
    if not assets:
        return []
    previous = {}
    if base:
        result = subprocess.run(['git', 'show', f'{base}:.github/release.toml'], capture_output=True, text=True)
        if result.returncode == 0:
            previous = {a['name']: a for a in tomllib.loads(result.stdout).get('assets', [])}
    chosen = []
    for asset in assets:
        old = previous.get(asset['name'])
        version = resolved(asset)['version']
        if old:
            old_version = resolved(old, base)['version']
            if tuple(map(int, version.split('.'))) < tuple(map(int, old_version.split('.'))):
                raise ValueError(f"Asset version moved backward: {asset['name']}")
            if version == old_version:
                continue
        chosen.append({'name': asset['name'], 'version': version})
    return chosen


def definitions(release):
    by_name = {a['name']: a for a in configured(release['config'])}
    for item in release.get('asset_releases', []):
        asset = by_name[item['name']]
        resolved_asset = resolved(asset)
        if publishing_provider(release['config']) == 'zs_asset_loader':
            # The pinned CLI owns storage details and packaging for script-built assets.
            resolved_asset['publish_command'] = (
                f'{shlex.quote(str(bootstrap_zs_asset_loader_cli.EXECUTABLE))} publish-assets '
                '"$RELEASE_ASSET" "$RELEASE_VERSION" "$RELEASE_DIRECTORY"')
            if 'script' in asset:
                resolved_asset['command'] = shlex.join([
                    'uv', 'run', '--no-project', '--python', '3.15.2', 'python',
                    '.github/scripts/asset_releases.py',
                    'build-script-assets', asset['script'],
                ]) + ' "$RELEASE_DIRECTORY" --target "$RELEASE_TARGET"'
        if resolved_asset['version'] != item['version']:
            raise ValueError(f"Asset version changed: {asset['name']}")
        yield resolved_asset, item


def publish(release, credentials):
    for asset, item in definitions(release):
        # Do not pass Cargo or GitHub write tokens to the project upload command.
        env = {k: v for k, v in os.environ.items()
               if k != 'GH_TOKEN' and not (k.startswith('CARGO_') and 'TOKEN' in k)}
        env.update(credentials, RELEASE_ASSET=asset['name'], RELEASE_VERSION=asset['version'],
                   RELEASE_DIRECTORY=asset['directory'])
        subprocess.run(['bash', '-e', '-c', asset['publish_command']], env=env, check=True)


def prepare_cli(config):
    """Install the configured published CLI for both recipe builds and uploads."""
    if publishing_provider(config) != 'zs_asset_loader':
        raise ValueError('CLI bootstrap requires the zs_asset_loader provider')
    return bootstrap_zs_asset_loader_cli.prepare(
        config['registry'], config['asset_publishing']['version'])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description='Prepare or run the configured asset-loader CLI')
    commands = parser.add_subparsers(dest='command', required=True)
    commands.add_parser('prepare-uploader', help='Install the configured published uploader')
    build = commands.add_parser('build-script-assets', help='Run a recipe with the configured CLI')
    build.add_argument('arguments', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    config = load_config()
    executable = prepare_cli(config)
    if args.command == 'build-script-assets':
        os.execv(executable, [str(executable), args.command, *args.arguments])
