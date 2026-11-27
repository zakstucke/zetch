# AUTOFILE
# Key: rust.release-config
# Generated file. Update through the repository template.
"""Infer one release registry from Cargo; load optional non-Cargo release settings.

Reads manifests without resolving dependencies or executing project code. Workspace
membership follows the explicit members/exclude scope used by the version checker.
"""

import fnmatch
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import tomllib


def registry_from_packages(packages):
    registries = set()
    for package in packages:
        publish = package.get('publish')
        if publish is False or publish == []:
            continue
        if not isinstance(publish, list) or len(publish) != 1:
            raise ValueError(f"{package['name']}: set package.publish to exactly one registry in Cargo.toml")
        registry = publish[0]
        if not isinstance(registry, str) or not re.fullmatch(r'[A-Za-z0-9_]+|crates-io', registry):
            raise ValueError(f"{package['name']}: invalid Cargo publish registry: {registry!r}")
        registries.add(registry)
    if len(registries) != 1:
        raise ValueError(f'Expected one release registry across publishable Cargo packages, found {sorted(registries)}')
    return registries.pop()


def load_config(revision=None):
    """Read working manifests, or the same inputs at a release checkpoint commit."""
    if revision is None:
        def read(path):
            return Path(path).read_text()
        root = tomllib.loads(read('Cargo.toml'))
        workspace = root.get('workspace', {})
        paths = {'Cargo.toml'}
        for pattern in workspace.get('members', []):
            paths.update(str(p) for p in Path('.').glob(pattern.rstrip('/') + '/Cargo.toml'))
        optional = Path('.github/release.toml')
        config = tomllib.loads(optional.read_text()) if optional.exists() else {}
    else:
        def read(path):
            return subprocess.check_output(['git', 'show', f'{revision}:{path}'], text=True)
        root = tomllib.loads(read('Cargo.toml'))
        workspace = root.get('workspace', {})
        tracked = subprocess.check_output(['git', 'ls-tree', '-r', '--name-only', '-z', revision], text=True).split('\0')
        paths = {p for p in tracked if PurePosixPath(p).name == 'Cargo.toml'}
        config = tomllib.loads(read('.github/release.toml')) if '.github/release.toml' in tracked else {}
    packages = []
    for path in sorted(paths):
        directory = str(PurePosixPath(path).parent)
        if directory != '.' and (
            not any(fnmatch.fnmatchcase(directory, p) for p in workspace.get('members', []))
            or any(fnmatch.fnmatchcase(directory, p) for p in workspace.get('exclude', []))
        ):
            continue
        manifest = tomllib.loads(read(path))
        if 'package' not in manifest:
            continue
        package = dict(manifest['package'])
        if isinstance(package.get('publish'), dict) and package['publish'].get('workspace') is True:
            package['publish'] = workspace.get('package', {}).get('publish')
        packages.append(package)
    registry = registry_from_packages(packages)
    return {**config, 'registry': registry}


if __name__ == '__main__':
    print(json.dumps(load_config()))
