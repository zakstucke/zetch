import json
import os
import pathlib
import subprocess
import typing as tp

# Set location env var for testing, so location always shows in error messages:
os.environ["ZETCH_LOCATION"] = "True"


class RenderResult(tp.TypedDict):
    debug: dict
    stdout: str


def binary_path() -> str:
    """Return the path to the zetch binary, relative to this file."""
    return str(pathlib.Path(__file__).parent.parent.parent / "target" / "debug" / "zetch")


def render(
    root: tp.Union[str, pathlib.Path],
    config_file: tp.Optional[tp.Union[str, "os.PathLike[str]"]] = None,
    force: bool = False,
    verbose: bool = False,
    extra_args: tp.Optional["list[str]"] = None,
) -> RenderResult:
    args = [binary_path(), "--debug", root]

    if config_file is not None:
        args += ["--config", str(config_file)]

    if force:
        args.insert(1, "--force")

    if verbose:
        args.insert(1, "--verbose")

    if extra_args is not None:
        args += extra_args

    p1 = subprocess.run(args, capture_output=True, text=True)
    total_output = f"{p1.stdout}\n{p1.stderr}".strip()
    if p1.returncode != 0:
        raise ValueError(total_output)
    print(total_output)

    with open(os.path.join(root, "zetch_debug.json"), "r") as file:
        result = tp.cast(dict, json.load(file))

    return {
        "debug": result,
        "stdout": p1.stdout,
    }


def init(root: tp.Union[str, pathlib.Path]):
    args = [binary_path(), "init"]
    p1 = subprocess.run(args, capture_output=True, text=True, cwd=root)
    total_output = f"{p1.stdout}\n{p1.stderr}".strip()
    if p1.returncode != 0:
        raise ValueError(total_output)
    else:
        print(total_output)


def run(
    args: "list[str]", custom_root: tp.Optional[pathlib.Path] = None, stdin: tp.Optional[str] = None
) -> str:
    """Run an arbitrary command, returning stdout and err combined. Raises ValueError on non-zero exit code."""
    p1 = subprocess.run(args, capture_output=True, text=True, cwd=custom_root, input=stdin)
    total_output = f"{p1.stdout}\n{p1.stderr}".strip()
    if p1.returncode != 0:
        raise ValueError(total_output)
    else:
        print(total_output)
    return total_output
