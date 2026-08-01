mod common;

use common::{Backend, TmpDir, data, mtime, run_ok_be};
use rstest::rstest;

struct Case {
    desc: &'static str,
    /// args after the filepath.
    args: Vec<&'static str>,
    filename: String,
    contents: String,
    expected: String,
}

fn case(
    desc: &'static str,
    args: &[&'static str],
    ext: &str,
    contents: &str,
    expected: &str,
) -> Case {
    Case {
        desc,
        args: args.to_vec(),
        filename: format!("foo.{ext}"),
        contents: contents.to_string(),
        expected: expected.to_string(),
    }
}

fn cases() -> Vec<Case> {
    let mut c = vec![];

    // Root object key:
    for (ext, cont) in [
        ("json", r#"{"ree": "roo"}"#),
        ("toml", r#"ree = "roo""#),
        ("yaml", "ree: roo"),
    ] {
        c.push(case("root_obj_key", &["ree"], ext, cont, "roo"));
    }
    // Middle index in root array (toml has no root arrays):
    for (ext, cont) in [
        ("json", r#"["bar", "baz", "foo"]"#),
        ("yaml", "- bar\n- baz\n- foo"),
    ] {
        c.push(case("root_arr_mid", &["1"], ext, cont, "baz"));
    }
    // End index in root array:
    for (ext, cont) in [
        ("json", r#"["bar", "baz", "foo"]"#),
        ("yaml", "- bar\n- baz\n- foo"),
    ] {
        c.push(case("root_arr_end", &["2"], ext, cont, "foo"));
    }
    // Nested object key:
    for (ext, cont) in [
        ("json", r#"{"ree": {"roo": "bar"}}"#),
        ("toml", r#"ree = {roo = "bar"}"#),
        ("toml", "[ree]\nroo = \"bar\""),
        ("yaml", "ree:\n  roo: bar"),
        ("yaml", "ree: {roo: bar}"),
    ] {
        c.push(case("nested_obj_key", &["ree.roo"], ext, cont, "bar"));
    }
    // Nested middle array index, then nested end array index (index 1 of a 2-element
    // array resolves to the same value — kept as two groups to mirror the original suite):
    for desc in ["nested_arr_mid", "nested_arr_end"] {
        for (ext, cont) in [
            ("json", r#"{"ree": {"roo": ["bar", "baz"]}}"#),
            ("toml", r#"ree = {roo = ["bar", "baz"]}"#),
            ("yaml", "ree:\n  roo:\n  - bar\n  - baz"),
            ("yaml", "ree: {roo: [bar, baz]}"),
        ] {
            c.push(case(desc, &["ree.roo.1"], ext, cont, "baz"));
        }
    }
    // Root object key with explicit raw output:
    for (ext, cont) in [
        ("json", r#"{"ree": "roo"}"#),
        ("toml", r#"ree = "roo""#),
        ("yaml", "ree: roo"),
    ] {
        c.push(case(
            "raw_output",
            &["ree", "--output=raw"],
            ext,
            cont,
            "roo",
        ));
    }
    // Root object key with explicit json output:
    for (ext, cont) in [
        ("json", r#"{"ree": "roo"}"#),
        ("toml", r#"ree = "roo""#),
        ("yaml", "ree: roo"),
    ] {
        c.push(case(
            "json_output",
            &["ree", "--output=json"],
            ext,
            cont,
            r#""roo""#,
        ));
    }
    // Read a non-basic object:
    for (ext, cont) in [
        ("json", r#"{"ree": {"roo": "bar"}}"#),
        ("toml", r#"ree = {roo = "bar"}"#),
        ("toml", "[ree]\nroo = \"bar\""),
        ("yaml", "ree:\n  roo: bar"),
    ] {
        c.push(case("read_obj", &["ree"], ext, cont, r#"{"roo":"bar"}"#));
    }
    // Read a non-basic array:
    for (ext, cont) in [
        ("json", r#"{"ree": ["roo", "bar"]}"#),
        ("toml", r#"ree = ["roo", "bar"]"#),
        ("yaml", "ree:\n- roo\n- bar"),
        ("yaml", "ree: [roo, bar]"),
    ] {
        c.push(case("read_arr", &["ree"], ext, cont, r#"["roo","bar"]"#));
    }
    // Complex file with comments etc:
    for ext in ["json", "toml", "yaml"] {
        c.push(Case {
            desc: "complex",
            args: vec!["phoneNumbers.1.type"],
            filename: format!("foo.{ext}"),
            contents: data(&format!("complex.{ext}")),
            expected: "work".to_string(),
        });
    }
    c
}

#[rstest]
fn file_cmd_read(#[values(Backend::Cli, Backend::Library)] backend: Backend) {
    for Case {
        desc,
        args,
        filename,
        contents,
        expected,
    } in cases()
    {
        let dir = TmpDir::new();
        let path = dir.file(&filename, &contents);
        let path_str = path.to_str().unwrap();
        let before = mtime(&path);

        let mut full = vec!["read", path_str];
        full.extend_from_slice(&args);
        let out = run_ok_be(backend, &full);

        assert_eq!(
            out, expected,
            "read case '{desc}' ({filename}) args={args:?} backend={backend:?}"
        );

        // Reading must not change the file (contents or mtime):
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            contents,
            "read case '{desc}' modified the file contents"
        );
        assert_eq!(mtime(&path), before, "read case '{desc}' touched the file");
    }
}
