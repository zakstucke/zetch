mod common;

use common::{Backend, TmpDir, as_committed, data, mtime, run_ok, run_ok_be};
use rstest::rstest;

struct Case {
    desc: &'static str,
    put_val: &'static str,
    /// args between the filepath and the put value.
    args: Vec<&'static str>,
    ext: &'static str,
    contents: String,
    expected: String,
}

fn c(
    desc: &'static str,
    put_val: &'static str,
    args: &[&'static str],
    ext: &'static str,
    contents: &str,
    expected: &str,
) -> Case {
    Case {
        desc,
        put_val,
        args: args.to_vec(),
        ext,
        contents: contents.to_string(),
        expected: expected.to_string(),
    }
}

// A json object put value used by several cases (json.dumps({"foo": "bar"})):
const FOO_BAR: &str = "{\"foo\": \"bar\"}";

#[allow(clippy::vec_init_then_push)]
fn cases() -> Vec<Case> {
    let mut v = vec![];

    // Modify root object:
    v.push(c(
        "root_obj_json",
        "hello!",
        &["ree"],
        "json",
        "{\"ree\": \"roo\"}",
        "{\n  \"ree\": \"hello!\"\n}\n",
    ));
    v.push(c(
        "root_obj_yaml",
        "hello!",
        &["ree"],
        "yaml",
        "ree: roo",
        "ree: hello!\n",
    ));
    v.push(c(
        "root_obj_toml",
        "hello!",
        &["ree"],
        "toml",
        "ree = \"roo\"",
        "ree = \"hello!\"\n",
    ));

    // Modify index in root array:
    v.push(c(
        "root_arr_json",
        "hello!",
        &["2"],
        "json",
        "[5, 6, \"foo\"]",
        "[\n  5,\n  6,\n  \"hello!\"\n]\n",
    ));
    v.push(c(
        "root_arr_yaml",
        "hello!",
        &["2"],
        "yaml",
        "- foo\n- bar\n- baz",
        "- foo\n- bar\n- hello!\n",
    ));

    // Push into root array (index 1 out of bounds treated as push):
    v.push(c(
        "root_push_json",
        "hello!",
        &["1"],
        "json",
        "[\"foo\"]",
        "[\n  \"foo\",\n  \"hello!\"\n]\n",
    ));
    v.push(c(
        "root_push_yaml",
        "hello!",
        &["1"],
        "yaml",
        "- foo",
        "- foo\n- hello!\n",
    ));

    // Modify nested object:
    v.push(c(
        "nested_obj_json",
        "hello!",
        &["ree.roo"],
        "json",
        "{\"ree\": {\"roo\": [\"bar\", \"baz\"]}}",
        "{\n  \"ree\": { \"roo\": \"hello!\" }\n}\n",
    ));
    v.push(c(
        "nested_obj_toml1",
        "hello!",
        &["ree.roo"],
        "toml",
        "ree = {roo = [\"bar\", \"baz\"]}",
        "ree = {roo = \"hello!\"}\n",
    ));
    v.push(c(
        "nested_obj_toml2",
        "hello!",
        &["ree.roo"],
        "toml",
        "[ree]\nroo = [\"bar\", \"baz\"]",
        "[ree]\nroo = \"hello!\"\n",
    ));
    v.push(c(
        "nested_obj_yaml1",
        "hello!",
        &["ree.roo"],
        "yaml",
        "ree:\n  roo:\n  - bar\n  - baz",
        "ree:\n  roo:\n  hello!\n",
    ));
    v.push(c(
        "nested_obj_yaml2",
        "hello!",
        &["ree.roo"],
        "yaml",
        "ree: {roo: [bar, baz]}",
        "ree: {roo: hello!}\n",
    ));

    // Modify index in nested array (json-coerced object value):
    v.push(c("nested_arr_json", FOO_BAR, &["ree.roo.0", "--coerce=json"], "json", "{\"ree\": {\"roo\": [\"bar\", \"baz\"]}}", "{\n  \"ree\": {\n    \"roo\": [\n      { \"foo\": \"bar\" },\n      \"baz\"\n    ]\n  }\n}\n"));
    v.push(c(
        "nested_arr_yaml",
        FOO_BAR,
        &["ree.roo.0", "--coerce=json"],
        "yaml",
        "ree:\n  roo:\n  - bar\n  - baz",
        "ree:\n  roo:\n  - foo: bar\n  - baz\n",
    ));
    v.push(c(
        "nested_arr_toml",
        FOO_BAR,
        &["ree.roo.0", "--coerce=json"],
        "toml",
        "ree = {roo = [\"bar\", \"baz\"]}",
        "ree = {roo = [{ foo = \"bar\" }, \"baz\"]}\n",
    ));
    v.push(c(
        "nested_arr_toml_aot",
        FOO_BAR,
        &["ree.roo.0", "--coerce=json"],
        "toml",
        "[[ree.roo]]\nfoo = \"baz\"\n\n[[ree.roo]]\nfoo = \"boo\"",
        "[[ree.roo]]\nfoo = \"bar\"\n\n[[ree.roo]]\nfoo = \"boo\"\n",
    ));

    // Push into nested array (index 1 out of bounds treated as push):
    v.push(c(
        "nested_push_json",
        FOO_BAR,
        &["ree.1", "--coerce=json"],
        "json",
        "{\"ree\": [\"bar\"]}",
        "{\n  \"ree\": [\n    \"bar\",\n    { \"foo\": \"bar\" }\n  ]\n}\n",
    ));
    v.push(c(
        "nested_push_yaml",
        FOO_BAR,
        &["ree.1", "--coerce=json"],
        "yaml",
        "ree:\n- bar",
        "ree:\n- bar\n- foo: bar\n",
    ));
    v.push(c(
        "nested_push_toml",
        FOO_BAR,
        &["ree.1", "--coerce=json"],
        "toml",
        "ree = [\"bar\"]",
        "ree = [\"bar\", { foo = \"bar\" }]\n",
    ));
    v.push(c(
        "nested_push_toml_aot",
        FOO_BAR,
        &["ree.1", "--coerce=json"],
        "toml",
        "[[ree]]\nroo = \"baz\"",
        "[[ree]]\nroo = \"baz\"\n\n[[ree]]\nfoo = \"bar\"\n",
    ));

    // Complex file edit should maintain full structure (including comments):
    for ext in ["json", "toml", "yaml"] {
        v.push(Case {
            desc: "complex",
            put_val: "NEW_TYPE",
            args: vec!["phoneNumbers.1.type"],
            ext,
            contents: data(&format!("complex.{ext}")),
            expected: data(&format!("complex_put_out.{ext}")),
        });
    }

    // Missing intermediary object keys should be auto created:
    v.push(c(
        "autocreate_json",
        "NEW",
        &["ree.roo.baz.bar"],
        "json",
        "{\"ree\": {}}",
        "{\n  \"ree\": {\n    \"roo\": {\n      \"baz\": { \"bar\": \"NEW\" }\n    }\n  }\n}\n",
    ));
    v.push(c(
        "autocreate_yaml",
        "NEW",
        &["ree.roo.baz.bar"],
        "yaml",
        "ree:\n  foo: null",
        "ree:\n  foo: null\n  roo:\n    baz:\n      bar: NEW\n",
    ));
    v.push(c(
        "autocreate_toml",
        "NEW",
        &["ree.roo.baz.bar"],
        "toml",
        "ree = {}",
        "ree = { roo = { baz = { bar = \"NEW\" } } }\n",
    ));

    // Untouched on identical object key put:
    v.push(c(
        "noop_obj_json",
        "{\"foo\": [1, 2, 3]}",
        &["ree", "--coerce=json"],
        "json",
        "{\"ree\": {\"foo\": [1, 2, 3]}}",
        "{\"ree\": {\"foo\": [1, 2, 3]}}",
    ));
    v.push(c(
        "noop_obj_yaml",
        "{\"foo\": [1, 2, 3]}",
        &["ree", "--coerce=json"],
        "yaml",
        "ree:\n  foo:\n  - 1\n  - 2\n  - 3",
        "ree:\n  foo:\n  - 1\n  - 2\n  - 3",
    ));
    v.push(c(
        "noop_obj_toml",
        "{\"foo\": [1, 2, 3]}",
        &["ree", "--coerce=json"],
        "toml",
        "ree = {foo = [1, 2, 3]}",
        "ree = {foo = [1, 2, 3]}",
    ));

    // Untouched on identical array index put:
    v.push(c(
        "noop_arr_json",
        "{\"foo\": [1, 2, 3]}",
        &["ree.0", "--coerce=json"],
        "json",
        "{\"ree\": [{\"foo\": [1, 2, 3]}, \"other\"]}",
        "{\"ree\": [{\"foo\": [1, 2, 3]}, \"other\"]}",
    ));
    v.push(c(
        "noop_arr_yaml",
        "{\"foo\": [1, 2, 3]}",
        &["ree.0", "--coerce=json"],
        "yaml",
        "ree:\n- foo:\n  - 1\n  - 2\n  - 3\n- other",
        "ree:\n- foo:\n  - 1\n  - 2\n  - 3\n- other",
    ));
    v.push(c(
        "noop_arr_toml",
        "{\"foo\": [1, 2, 3]}",
        &["ree.0", "--coerce=json"],
        "toml",
        "ree = [{foo = [1, 2, 3]}, \"other\"]",
        "ree = [{foo = [1, 2, 3]}, \"other\"]",
    ));

    // Comments maintained on object key replace:
    v.push(c(
        "comment_obj_json", "NEW", &["ree.foo"], "json",
        "{\"ree\": {\n// Above comment\n\"foo\": /* Crazy loc! */ \"OLD\" // Side comment\n// Below comment\n}}",
        "{\n  \"ree\": {\n    // Above comment\n    /* Crazy loc! */\n    \"foo\": \"NEW\", // Side comment\n    // Below comment\n  }\n}\n",
    ));
    v.push(c(
        "comment_obj_yaml",
        "NEW",
        &["ree.foo"],
        "yaml",
        "ree:\n  # Above comment\n  foo: OLD\n  # Below comment",
        "ree:\n  # Above comment\n  foo: NEW\n  # Below comment\n",
    ));
    v.push(c(
        "comment_obj_toml1",
        "NEW",
        &["ree.foo"],
        "toml",
        "[ree]\n# Above comment\nfoo = \"OLD\" # Side comment\n# Below comment",
        "[ree]\n# Above comment\nfoo = \"NEW\" # Side comment\n# Below comment\n",
    ));
    v.push(c(
        "comment_obj_toml2", "NEW", &["ree.foo"], "toml",
        "[ree]\n# Other above\nrah = \"ROO\" # Other side\n# Above comment\nfoo = \"OLD\" # Side comment\n# Below comment",
        "[ree]\n# Other above\nrah = \"ROO\" # Other side\n# Above comment\nfoo = \"NEW\" # Side comment\n# Below comment\n",
    ));

    // Comments maintained on array key replace:
    v.push(c(
        "comment_arr_json", "NEW", &["ree.foo.1"], "json",
        "{\"ree\": {\"foo\": [\"a\",\n// Above comment\n\"OLD\", // Side comment\n// Below comment\n \"c\"]}}",
        "{\n  \"ree\": {\n    \"foo\": [\n      \"a\",\n      // Above comment\n      \"NEW\", // Side comment\n      // Below comment\n      \"c\"\n    ]\n  }\n}\n",
    ));
    v.push(c(
        "comment_arr_yaml",
        "NEW",
        &["ree.foo.1"],
        "yaml",
        "ree:\n  foo:\n  - a\n  # Above comment\n  - OLD\n  # Below comment\n  - c",
        "ree:\n  foo:\n  - a\n  # Above comment\n  - NEW\n  # Below comment\n  - c",
    ));
    v.push(c(
        "comment_arr_toml", "NEW", &["ree.foo.1"], "toml",
        "ree = {foo = [\n\"a\", # Above comment\n\"OLD\", # Side comment\n# Below comment\n \"c\"]}",
        "ree = {foo = [\n\"a\", # Above comment\n\"NEW\", # Side comment\n# Below comment\n \"c\"]}",
    ));

    // Toml comments maintained on array-of-tables replace (needs an object, not a string):
    v.push(c(
        "comment_toml_aot", "{\"baz\": \"NEW\"}", &["ree.foo.1", "--coerce=json"], "toml",
        "[[ree.foo]]\nbaz = \"bar\"\n\n# Above comment\n[[ree.foo]] # Side comment on header\nbaz = \"OLD\"\n# Below comment\n\n[[ree.foo]]\nbaz = \"boo\"",
        "[[ree.foo]]\nbaz = \"bar\"\n\n# Above comment\n[[ree.foo]] # Side comment on header\nbaz = \"NEW\"\n# Below comment\n\n[[ree.foo]]\nbaz = \"boo\"",
    ));

    // Toml auto array-of-tables if a new array:
    v.push(c(
        "toml_new_aot",
        "{\"harness\": true, \"name\": \"transcribe\" }",
        &["bench.-1", "--coerce=json"],
        "toml",
        "",
        "[[bench]]\nharness = true\nname = \"transcribe\"\n",
    ));

    // Toml appending to an existing array-of-tables:
    v.push(c(
        "toml_append_aot",
        "{\"roo\": true}",
        &["foo.bar.-1", "--coerce=json"],
        "toml",
        "[[foo.bar]]\nree = true",
        "[[foo.bar]]\nree = true\n\n[[foo.bar]]\nroo = true\n",
    ));

    v
}

#[rstest]
fn file_cmd_put(#[values(Backend::Cli, Backend::Library)] backend: Backend) {
    for Case {
        desc,
        put_val,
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

        let mut full = vec!["put", path_str];
        full.extend_from_slice(&args);
        full.push(put_val);
        run_ok_be(backend, &full);

        let actual = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            as_committed(&actual),
            expected.trim(),
            "put case '{desc}' ({ext}) backend={backend:?} args={args:?} val={put_val:?}\n--- got ---\n{actual}\n--- want ---\n{expected}"
        );

        // If the file shouldn't have changed, it shouldn't have been rewritten at all:
        if contents == expected {
            assert_eq!(mtime(&path), before, "put no-op '{desc}' touched the file");
        }
    }
}

/// Inline string source: put outputs the modified contents to stdout.
#[test]
fn file_cmd_put_inline_content() {
    let cases: &[(&[&str], &str)] = &[
        (
            &["{\"foo\": \"bar\"}", "foo", "baz", "--json"],
            "{\n  \"foo\": \"baz\"\n}",
        ),
        (&["foo: bar", "foo", "baz"], "foo: baz"),
        (&["foo = \"bar\"", "foo", "baz", "--toml"], "foo = \"baz\""),
    ];

    for (args, expected) in cases {
        let mut put = vec!["put"];
        put.extend_from_slice(args);
        assert_eq!(run_ok(&put), *expected, "put inline args={args:?}");
    }
}
