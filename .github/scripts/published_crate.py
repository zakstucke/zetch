# AUTOFILE
# Key: rust.published-crate-lookup
# Generated file. Update through the repository template.
"""Read published crate metadata without treating lookup failures as absence."""

from dataclasses import dataclass, field
import os
import re
import subprocess

from version_policy import version_key


@dataclass(frozen=True)
class PublishedCrate:
    """Registry facts; release stages decide how to use each fresh observation."""
    version: str
    dependencies: dict[tuple[str, str], list[str]] = field(default_factory=dict)


def published_info(registry, package):
    result = subprocess.run(
        ["cargo", "info", "--verbose", "--registry", registry, package],
        capture_output=True, text=True,
        env={**os.environ, "CARGO_TERM_COLOR": "never"},
    )
    if result.returncode == 0:
        return _parse_metadata(result.stdout)
    diagnostics = result.stderr.strip().splitlines()
    # Cargo uses 101 for many failures. Only its explicit missing-crate diagnostic
    # establishes absence; authentication and transport failures must remain errors.
    missing = rf"error: could not find `{re.escape(package)}` in registry `[^`]+`"
    if (result.returncode == 101 and diagnostics
            and re.fullmatch(missing, diagnostics[-1])
            and sum(line.startswith("error:") for line in diagnostics) == 1):
        return None
    raise RuntimeError(f"Registry lookup failed for {package}:\n{result.stderr.strip()}")


def _parse_metadata(info):
    match = re.search(r"^version: (\S+)", info, re.MULTILINE)
    if not match:
        raise ValueError("Cargo returned no published version")
    version = match[1]
    version_key(version)
    dependencies = {}
    kind = None
    for line in info.splitlines():
        if line and not line[0].isspace():
            kind = line[:-1] if line in ('dependencies:', 'build-dependencies:') else None
        elif kind and line.strip():
            name, separator, requirement = line.strip().lstrip('+').partition('@')
            if not separator:
                raise ValueError(f'Malformed Cargo dependency: {line}')
            dependencies.setdefault((kind, name), []).append(requirement)
    return PublishedCrate(version, dependencies)
