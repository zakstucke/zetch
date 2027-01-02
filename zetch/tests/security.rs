mod common;

use common::{Backend, TmpDir, run_be, zetch};
use rstest::rstest;
use serde_json::{Value, json};
use zetch::{Document, FileType};

#[rstest]
fn path_errors_do_not_include_values(#[values(Backend::Cli, Backend::Library)] backend: Backend) {
    let dir = TmpDir::new();
    for (ext, contents) in [
        (
            "json",
            r#"{"secret":"SYNTHETIC_SECRET","items":["SYNTHETIC_SECRET"]}"#,
        ),
        (
            "yaml",
            "secret: SYNTHETIC_SECRET\nitems: [SYNTHETIC_SECRET]\n",
        ),
        (
            "toml",
            "secret = \"SYNTHETIC_SECRET\"\nitems = [\"SYNTHETIC_SECRET\"]\n",
        ),
    ] {
        let file = dir.file(&format!("config.{ext}"), contents);
        let file = file.to_str().unwrap();
        for (args, expected) in [
            (
                vec!["read", file, "missing.child"],
                "Invalid key 'missing' at path location ''",
            ),
            (
                vec!["read", file, "items.5.x"],
                "Invalid key '5' at path location 'items'",
            ),
            (
                vec!["put", file, "items.5.x", "new"],
                "Invalid key '5' at path location 'items'",
            ),
            (
                vec!["read", file, "secret.child.x"],
                "Invalid key 'child' at path location 'secret'",
            ),
            (
                vec!["put", file, "secret.child.x", "new"],
                "Invalid key 'child' at path location 'secret'",
            ),
            (
                vec!["del", file, "secret.child.x"],
                "Invalid key 'child' at path location 'secret'",
            ),
        ] {
            let result = run_be(backend, &args);
            assert!(!result.success, "{args:?}");
            assert!(result.stderr.contains("FilePathError"), "{}", result.stderr);
            assert!(result.stderr.contains(expected), "{}", result.stderr);
            assert!(!result.combined().contains("SYNTHETIC_SECRET"));
            assert_eq!(std::fs::read_to_string(file).unwrap(), contents);
        }
    }
}

#[rstest]
#[case("[\n// heading\n\"first\", \"second\"]", json!(["first"]))]
#[case("[\n// heading\n\n\"first\", \"second\"]", json!(["first"]))]
#[case("[\"first\",\n\n// heading\n\n\"second\", \"third\"]", json!(["first", "third"]))]
fn array_deletion_ignores_comment_and_newline_positions(
    #[case] input: &str,
    #[case] expected: Value,
) {
    let mut document = Document::from_str(input, FileType::Json).unwrap();
    assert!(document.delete(["1"]).unwrap());
    assert_eq!(document.read([] as [&str; 0]).unwrap(), expected);
    assert!(document.as_str().contains("// heading"));

    let dir = TmpDir::new();
    let file = dir.file("config.json", input);
    let output = zetch().arg("del").arg(&file).arg("1").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        Document::open(file).unwrap().read([] as [&str; 0]).unwrap(),
        expected
    );
}
