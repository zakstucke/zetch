# AUTOFILE
# Key: rust.crate-version-policy
# Generated file. Update through the repository template.
"""Shared dependency compatibility policy for CI and publishing.

Only stable, full-version caret upgrades are proven compatible. Unchanged
requirements are safe; changed prereleases and complex requirements fail closed.
"""

import re


def version_key(version):
    """SemVer precedence, ignoring build metadata."""
    identifier = r"[0-9A-Za-z-]+"
    match = re.fullmatch(
        rf"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
        rf"(?:-({identifier}(?:\.{identifier})*))?"
        rf"(?:\+{identifier}(?:\.{identifier})*)?",
        version,
    )
    if not match:
        raise ValueError(f"Invalid SemVer version: {version}")
    major, minor, patch, prerelease = match.groups()
    identifiers = []
    for part in prerelease.split(".") if prerelease else []:
        if part.isdigit():
            if len(part) > 1 and part.startswith("0"):
                raise ValueError(f"Invalid SemVer version: {version}")
            identifiers.append((0, int(part)))
        else:
            identifiers.append((1, part))
    return (int(major), int(minor), int(patch), prerelease is None, identifiers)


def compatible_upgrade(old, new):
    """Recognize stable, full-version Cargo caret upgrades; fail closed otherwise."""
    if old == new and isinstance(old, str):
        return True
    try:
        previous, current = version_key(old), version_key(new)
    except (TypeError, ValueError):
        return False
    if not previous[3] or not current[3] or current < previous:
        return False
    # Cargo compatibility follows the leftmost nonzero component, including 0.0.x.
    boundary = next((i + 1 for i, value in enumerate(previous[:3]) if value), 3)
    return previous[:boundary] == current[:boundary]
