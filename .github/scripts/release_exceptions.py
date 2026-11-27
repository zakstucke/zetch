# AUTOFILE
# Key: rust.crate-release-exceptions
# Generated file. Update through the repository template.
"""Shared validation for release exceptions and version-bump waivers."""

import tomllib

from version_policy import version_key

PATH = '.github/release-exceptions.toml'
CHECKS = {'dependency-policy', 'api-compatibility'}


def parse(text):
    config = tomllib.loads(text)
    result = {}
    entries = config.get('exception', [])
    if not isinstance(entries, list):
        raise ValueError('Release exceptions must be an array of tables')
    for entry in entries:
        if not isinstance(entry, dict) or set(entry) != {'crate', 'version', 'check', 'reason'}:
            raise ValueError('Release exceptions require crate, version, check, and reason')
        if any(not isinstance(value, str) or not value.strip() for value in entry.values()):
            raise ValueError('Release exception values must be non-empty strings')
        if entry['check'] not in CHECKS:
            raise ValueError(f'Invalid release exception: {entry}')
        version_key(entry['version'])
        key = (entry['crate'], entry['version'], entry['check'])
        if key in result:
            raise ValueError(f'Duplicate release exception: {key}')
        result[key] = entry['reason']
    waiver = config.get('version-bump-waiver')
    if waiver is not None:
        if (not isinstance(waiver, dict) or set(waiver) != {'id', 'reason'}
                or any(not isinstance(value, str) or not value.strip() for value in waiver.values())):
            raise ValueError('Version-bump waiver requires non-empty string id and reason')
    return result, waiver


def previous_waiver_id(text):
    """Read only the historical ID; old policy schemas must not block a repair."""
    try:
        waiver = tomllib.loads(text).get('version-bump-waiver', {})
    except tomllib.TOMLDecodeError:
        return None
    identity = waiver.get('id') if isinstance(waiver, dict) else None
    return identity if isinstance(identity, str) else None
