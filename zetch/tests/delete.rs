mod common;

use common::{Backend, TmpDir, as_committed, data, mtime, run_ok, run_ok_be};
use rstest::rstest;

struct Case {
    desc: &'static str,
    args: Vec<&'static str>,
    ext: &'static str,
    contents: String,
    expected: String,
}

fn c(
    desc: &'static str,
    args: &[&'static str],
    ext: &'static str,
    contents: &str,
    expected: &str,
) -> Case {
    Case {
        desc,
        args: args.to_vec(),
        ext,
        contents: contents.to_string(),
        expected: expected.to_string(),
    }
}

#[allow(clippy::vec_init_then_push)]
fn cases() -> Vec<Case> {
    let mut v = vec![];

    // Delete from root object:
    v.push(c(
        "root_obj_json",
        &["ree"],
        "json",
        "{\"ree\": \"roo\"}",
        "{}",
    ));
    v.push(c("root_obj_yaml", &["ree"], "yaml", "ree: roo", ""));
    v.push(c("root_obj_toml", &["ree"], "toml", "ree = \"roo\"", ""));

    // Delete middle item in root array (toml has no root arrays):
    v.push(c(
        "root_arr_mid_json",
        &["1"],
        "json",
        "[5, 6, \"foo\"]",
        "[\n  5,\n  \"foo\"\n]\n",
    ));
    v.push(c(
        "root_arr_mid_yaml",
        &["1"],
        "yaml",
        "- foo\n- bar\n- baz",
        "- foo\n- baz\n",
    ));

    // Delete last item in root array:
    v.push(c(
        "root_arr_end_json",
        &["2"],
        "json",
        "[5, 6, \"foo\"]",
        "[\n  5,\n  6\n]\n",
    ));
    v.push(c(
        "root_arr_end_yaml",
        &["2"],
        "yaml",
        "- foo\n- bar\n- baz",
        "- foo\n- bar\n",
    ));

    // Delete from nested object:
    v.push(c(
        "nested_obj_json",
        &["ree.roo"],
        "json",
        "{\"ree\": {\"roo\": [\"bar\", \"baz\"]}}",
        "{\n  \"ree\": {}\n}\n",
    ));
    v.push(c(
        "nested_obj_yaml1",
        &["ree.roo"],
        "yaml",
        "ree:\n  roo:\n  - bar\n  - baz",
        "ree:",
    ));
    v.push(c(
        "nested_obj_yaml2",
        &["ree.roo"],
        "yaml",
        "ree: {roo: [bar, baz]}",
        "ree: {}\n",
    ));
    v.push(c(
        "nested_obj_toml1",
        &["ree.roo"],
        "toml",
        "ree = {roo = [\"bar\", \"baz\"]}",
        "ree = {}\n",
    ));
    v.push(c(
        "nested_obj_toml2",
        &["ree.roo"],
        "toml",
        "[ree]\nroo = [\"bar\", \"baz\"]",
        "[ree]\n",
    ));

    // Delete middle item from nested array:
    v.push(c(
        "nested_arr_mid_json",
        &["ree.roo.0"],
        "json",
        "{\"ree\": {\"roo\": [\"bar\", \"baz\"]}}",
        "{\n  \"ree\": {\n    \"roo\": [\"baz\"]\n  }\n}\n",
    ));
    v.push(c(
        "nested_arr_mid_yaml1",
        &["ree.roo.0"],
        "yaml",
        "ree:\n  roo:\n  - bar\n  - baz",
        "ree:\n  roo:\n\n  - baz",
    ));
    v.push(c(
        "nested_arr_mid_yaml2",
        &["ree.roo.0"],
        "yaml",
        "ree: {roo: [bar, baz]}",
        "ree: {roo: [ baz]}",
    ));
    v.push(c(
        "nested_arr_mid_toml1",
        &["ree.roo.0"],
        "toml",
        "ree = {roo = [\"bar\", \"baz\"]}",
        "ree = {roo = [ \"baz\"]}\n",
    ));
    v.push(c(
        "nested_arr_mid_toml2",
        &["ree.roo.0"],
        "toml",
        "[ree]\nroo = [\"bar\", \"baz\"]",
        "[ree]\nroo = [ \"baz\"]\n",
    ));
    v.push(c(
        "nested_arr_mid_toml_aot",
        &["ree.roo.0"],
        "toml",
        "[[ree.roo]]\nfoo = \"bar\"\n\n[[ree.roo]]\nfoo = \"baz\"",
        "[[ree.roo]]\nfoo = \"baz\"\n",
    ));

    // Delete end item from nested array:
    v.push(c(
        "nested_arr_end_json",
        &["ree.roo.1"],
        "json",
        "{\"ree\": {\"roo\": [\"bar\", \"baz\"]}}",
        "{\n  \"ree\": {\n    \"roo\": [\"bar\"]\n  }\n}\n",
    ));
    v.push(c(
        "nested_arr_end_yaml1",
        &["ree.roo.1"],
        "yaml",
        "ree:\n  roo:\n  - bar\n  - baz",
        "ree:\n  roo:\n  - bar\n",
    ));
    v.push(c(
        "nested_arr_end_yaml2",
        &["ree.roo.1"],
        "yaml",
        "ree: {roo: [bar, baz]}",
        "ree: {roo: [bar]}\n",
    ));
    v.push(c(
        "nested_arr_end_toml1",
        &["ree.roo.1"],
        "toml",
        "ree = {roo = [\"bar\", \"baz\"]}",
        "ree = {roo = [\"bar\"]}\n",
    ));
    v.push(c(
        "nested_arr_end_toml2",
        &["ree.roo.1"],
        "toml",
        "[ree]\nroo = [\"bar\", \"baz\"]",
        "[ree]\nroo = [\"bar\"]\n",
    ));
    v.push(c(
        "nested_arr_end_toml_aot",
        &["ree.roo.1"],
        "toml",
        "[[ree.roo]]\nfoo = \"bar\"\n\n[[ree.roo]]\nfoo = \"baz\"",
        "[[ree.roo]]\nfoo = \"bar\"\n",
    ));

    // Complex file: comments etc must all be maintained on rewrite:
    for ext in ["json", "toml", "yaml"] {
        v.push(Case {
            desc: "complex",
            args: vec!["phoneNumbers.1.type"],
            ext,
            contents: data(&format!("complex.{ext}")),
            expected: data(&format!("complex_delete_out.{ext}")),
        });
    }

    // No error or file change when intermediary or target key doesn't exist:
    for path in ["ree.roo.bar", "ree.roo"] {
        v.push(c(
            "noop_json",
            &[path],
            "json",
            "{\"ree\": {\"bar\": \"baz\"}}",
            "{\"ree\": {\"bar\": \"baz\"}}",
        ));
        v.push(c(
            "noop_yaml",
            &[path],
            "yaml",
            "ree:\n  bar: baz",
            "ree:\n  bar: baz",
        ));
        v.push(c(
            "noop_toml",
            &[path],
            "toml",
            "ree = {bar = \"baz\"}",
            "ree = {bar = \"baz\"}",
        ));
    }

    v
}

#[rstest]
fn file_cmd_delete(#[values(Backend::Cli, Backend::Library)] backend: Backend) {
    for Case {
        desc,
        args,
        ext,
        contents,
        expected,
    } in cases()
    {
        let dir = TmpDir::new();
        let path = dir.file(&format!("foo.{ext}"), &contents);
        let path_str = path.to_str().unwrap();
        let before = mtime(&path);

        let mut full = vec!["del", path_str];
        full.extend_from_slice(&args);
        run_ok_be(backend, &full);

        let actual = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            as_committed(&actual),
            expected.trim(),
            "delete case '{desc}' ({ext}) backend={backend:?} args={args:?}\n--- got ---\n{actual}\n--- want ---\n{expected}"
        );

        // If the file shouldn't have changed, it shouldn't have been rewritten at all:
        if contents == expected {
            assert_eq!(
                mtime(&path),
                before,
                "delete no-op '{desc}' touched the file"
            );
        }
    }
}

/// Inline string source: put/del output the modified contents to stdout instead of writing.
#[test]
fn file_cmd_delete_inline_content() {
    let cases: &[(&[&str], &str)] = &[
        (
            &["{\"foo\": \"bar\", \"ree\": \"roo\"}", "ree", "--json"],
            "{\n  \"foo\": \"bar\"\n}",
        ),
        (&["foo: bar\n\nree: roo", "ree"], "foo: bar"),
        (
            &["foo = \"bar\"\n\nree = \"roo\"", "ree", "--toml"],
            "foo = \"bar\"",
        ),
    ];

    for (args, expected) in cases {
        let mut del = vec!["del"];
        del.extend_from_slice(args);
        assert_eq!(run_ok(&del), *expected, "del inline args={args:?}");

        // The `delete` alias should behave identically:
        let mut delete = vec!["delete"];
        delete.extend_from_slice(args);
        assert_eq!(
            run_ok(&delete),
            *expected,
            "delete-alias inline args={args:?}"
        );
    }
}
