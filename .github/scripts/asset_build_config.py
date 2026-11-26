# AUTOFILE
# Key: rust.asset-build-config
# Generated file. Update through the repository template.
"""Shared native target definitions and build settings, generated from shared tool pins."""

TARGETS = {
    'mac-arm64': {'runner': 'macos-26', 'triple': 'aarch64-apple-darwin'},
    'glibc-x86_64': {'runner': 'ubuntu-26.04', 'triple': 'x86_64-unknown-linux-gnu'},
    'glibc-arm64': {'runner': 'ubuntu-26.04-arm', 'triple': 'aarch64-unknown-linux-gnu'},
    'musl-x86_64': {'runner': 'ubuntu-26.04', 'triple': 'x86_64-unknown-linux-musl'},
    'musl-arm64': {'runner': 'ubuntu-26.04-arm', 'triple': 'aarch64-unknown-linux-musl'},
}
DEFAULT_TARGETS = ('glibc-x86_64', 'glibc-arm64')
RUST_BUILD = {'compiler': '1.100.0', 'musl_image': 'rust:1.100.0-alpine3.24@sha256:8d0e82abfdf9a38071e07cabc5afba4ddbe077631a80e4e742a760c38beadc33'}
