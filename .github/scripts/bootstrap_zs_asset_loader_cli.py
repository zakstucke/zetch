# AUTOFILE
# Key: rust.asset-loader-bootstrap
# Generated file. Update through the repository template.
"""Install an exact registry asset-loader executable without compiling or publishing.

Requires Cargo, rustc, and Python with Zstandard support. Registry credentials
come from Cargo's normal configuration; no release configuration is needed.
"""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

PACKAGE = 'zs_asset_loader_cli'
EXECUTABLE = Path('target/release-tools') / PACKAGE

# Archive names inside the published package, indexed by the native Rust target.
HOST_TARGETS = {
    'aarch64-apple-darwin': 'mac-arm64',
    'x86_64-unknown-linux-gnu': 'glibc-x86_64',
    'aarch64-unknown-linux-gnu': 'glibc-arm64',
    'x86_64-unknown-linux-musl': 'musl-x86_64',
    'aarch64-unknown-linux-musl': 'musl-arm64',
}


def has_version(destination, version):
    """Reuse a trusted local installation when it reports the requested version."""
    try:
        result = subprocess.run([str(destination.resolve()), '--version'],
                                check=True, capture_output=True, text=True, timeout=10)
        return result.stdout.strip() == f'zs-asset-loader {version}'
    except (OSError, subprocess.SubprocessError, UnicodeError):
        return False


def prepare(registry, version, destination=EXECUTABLE):
    """Reuse the requested version, or fetch it using Cargo read credentials."""
    if not re.fullmatch(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)', version):
        raise ValueError('Choose an exact stable CLI version (major.minor.patch)')
    destination = Path(destination)
    if has_version(destination, version):
        return destination.resolve()
    destination.parent.mkdir(parents=True, exist_ok=True)
    host = next(line.removeprefix('host: ') for line in
                subprocess.check_output(['rustc', '-vV'], text=True).splitlines()
                if line.startswith('host: '))
    target = HOST_TARGETS.get(host)
    if target is None:
        raise ValueError(f'No asset loader bootstrap target for {host}')
    # `cargo info` downloads binary-only packages too; dependency metadata omits
    # them. Isolate its cache so another registry's same-name crate cannot win.
    with tempfile.TemporaryDirectory() as directory:
        cargo_home = Path(directory)
        original_home = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo')).resolve()
        # Preserve local registry and credential-provider configuration without
        # copying secrets. Project .cargo configuration still comes from cwd.
        for name in ('config', 'config.toml', 'credentials', 'credentials.toml'):
            source = original_home / name
            if source.is_file():
                (cargo_home / name).symlink_to(source)
        subprocess.run(['cargo', 'info', '--registry', registry,
                        f'{PACKAGE}@{version}'], check=True, stdout=sys.stderr,
                       env={**os.environ, 'CARGO_HOME': str(cargo_home)})
        packages = list((cargo_home / 'registry/src').glob(f'*/{PACKAGE}-{version}'))
        if len(packages) != 1:
            raise ValueError('Expected one pinned asset loader package')
        archive = packages[0] / 'dist' / f'app-{target}.tar.zst'
        if not archive.is_file():
            raise ValueError(f'Published {PACKAGE} {version} has no {target} bootstrap archive; '
                             'choose a CLI version published for this host')
        install_archive(archive, target, destination)
    return destination.resolve()


def install_archive(archive, target, destination):
    """Copy only the expected regular executable; never extract archive paths."""
    with tarfile.open(archive, 'r:zst') as contents:
        members = contents.getmembers()
        if len(members) != 1 or members[0].name != f'app-{target}' or not members[0].isfile():
            raise ValueError('Invalid asset loader bootstrap archive')
        # Replace only after the entire executable has been extracted successfully.
        with tempfile.TemporaryDirectory(dir=destination.parent) as directory:
            staged = Path(directory) / PACKAGE
            with contents.extractfile(members[0]) as source, staged.open('wb') as output:
                shutil.copyfileobj(source, output)
            staged.chmod(0o755)
            staged.replace(destination)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--registry', required=True, help='Cargo registry alias')
    parser.add_argument('--version', required=True, help='Exact published CLI version')
    parser.add_argument('--destination', type=Path, default=EXECUTABLE,
                        help='Executable path (default: %(default)s)')
    args = parser.parse_args()
    print(prepare(args.registry, args.version, args.destination))
