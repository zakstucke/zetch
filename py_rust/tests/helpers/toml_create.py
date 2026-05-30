import toml

from .types import InputConfig


def toml_create(config: InputConfig) -> str:
    """Create a TOML string from a dictionary."""
    return toml.dumps(config)
