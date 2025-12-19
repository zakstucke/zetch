from .helpers import cli
from .helpers.tmp_file_manager import TmpFileManager

sample_config = """
[context.static]
  STAT_TEST_VAR = { value = ["Hello", "World"] }

[context.env]
  ENV_TEST_VAR = { default = { value = "World" } }

[context.cli]
  CLI_TEST_VAR = { commands = ["echo 1"], coerce = "int" }
"""


def test_run_command():
    with TmpFileManager() as manager:
        result = cli.run(
            [
                cli.binary_path(),
                "run",
                manager.root_dir,
                "--config",
                str(manager.tmpfile(sample_config)),
                "--",
                "bash",
                "-c",
                "echo $STAT_TEST_VAR $ENV_TEST_VAR $CLI_TEST_VAR",
            ]
        )
        assert result.endswith(
            '["Hello","World"] "World" 1'
        ), f"Unexpected output: {result}, expected to end with 'Hello World 1'"
