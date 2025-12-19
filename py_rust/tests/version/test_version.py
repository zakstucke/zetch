import pytest

from ..helpers import cli, utils


@pytest.mark.parametrize(
    "args",
    [
        # Make sure all supported versions act the same:
        ["--version"],
        ["-V"],
        ["version"],
    ],
)
def test_cli_version(args: "list[str]"):
    """Confirm the zetch version command works correctly."""
    res = cli.run([cli.binary_path(), *args])
    assert res.startswith(
        "zetch {}".format(utils.get_current_version())
    ), f"Expected version output to start with 'zetch {utils.get_current_version()}', got: {res}"
    # Should be including the path to the executable in brackets at the end:
    assert res.endswith("zetch)"), f"Expected version output to end with 'zetch)', got: {res}"
