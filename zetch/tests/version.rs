mod common;

use common::run_ok;

/// All the supported ways of asking for the version should behave the same.
#[test]
fn cli_version() {
    let expected_prefix = format!("zetch {}", env!("CARGO_PKG_VERSION"));

    for args in [["--version"], ["-V"], ["version"]] {
        let out = run_ok(&args);
        assert!(
            out.starts_with(&expected_prefix),
            "expected version output to start with {expected_prefix:?}, got: {out:?}"
        );
        // Should include the path to the executable in brackets at the end:
        assert!(
            out.ends_with("zetch)"),
            "expected version output to end with 'zetch)', got: {out:?}"
        );
    }
}
