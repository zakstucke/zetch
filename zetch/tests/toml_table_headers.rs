use rstest::rstest;
use serde_json::json;
use zetch::{Document, Error, FileType};

fn assert_no_op(doc: &mut Document, path: &[&str]) {
    let output = doc.as_str().to_owned();
    assert!(!doc.ensure_toml_table_header(path).unwrap());
    assert_eq!(doc.as_str(), output);
    let mut reparsed = Document::from_str(&output, FileType::Toml).unwrap();
    assert!(!reparsed.ensure_toml_table_header(path).unwrap());
    assert_eq!(reparsed.as_str(), output);
}

#[test]
fn creates_only_the_requested_empty_table() {
    let mut doc = Document::from_str("", FileType::Toml).unwrap();
    assert!(doc.ensure_toml_table_header(["foo", "bar"]).unwrap());
    assert_eq!(doc.as_str(), "[foo.bar]\n");
    assert_eq!(doc.read(["foo", "bar"]).unwrap(), json!({}));
    assert_no_op(&mut doc, &["foo", "bar"]);
    assert_no_op(&mut doc, &[]);
}

#[test]
fn ordinary_writes_fill_tables_and_keep_leaf_objects_inline() {
    let mut doc = Document::from_str("", FileType::Toml).unwrap();
    doc.ensure_toml_table_header(["workspace", "lints", "rust"])
        .unwrap();
    doc.put_if_missing(["workspace", "lints", "rust", "unknown_lints"], "allow")
        .unwrap();
    doc.ensure_toml_table_header(["workspace", "lints", "clippy"])
        .unwrap();
    let value = json!({"level": "warn", "priority": -1});
    doc.put(["workspace", "lints", "clippy", "pedantic"], &value)
        .unwrap();
    assert_eq!(
        doc.as_str(),
        r#"[workspace.lints.rust]
unknown_lints = "allow"

[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
"#
    );
    assert!(
        !doc.put_if_missing(["workspace", "lints", "rust", "unknown_lints"], "deny")
            .unwrap()
    );
    assert_eq!(
        doc.read(["workspace", "lints", "rust", "unknown_lints"])
            .unwrap(),
        json!("allow")
    );
    assert_no_op(&mut doc, &["workspace", "lints", "clippy"]);
}

#[rstest]
#[case::put(false)]
#[case::put_if_missing(true)]
fn ordinary_put_methods_still_create_inline_tables(#[case] only_if_missing: bool) {
    let mut doc = Document::from_str("", FileType::Toml).unwrap();
    let path = ["workspace", "lints", "rust", "unknown_lints"];
    if only_if_missing {
        doc.put_if_missing(path, "allow").unwrap();
    } else {
        doc.put(path, "allow").unwrap();
    }
    assert_eq!(
        doc.as_str(),
        "workspace = { lints = { rust = { unknown_lints = \"allow\" } } }\n"
    );
}

#[rstest]
#[case::table_with_comments("[foo.bar] # policy\nx = 1 # x\n")]
#[case::table_with_crlf("[foo.bar]\r\nx = 1 # policy\r\n")]
#[case::table_under_dotted_parent(
    r#"foo.x = 1
[foo.bar]
y = 2
"#
)]
#[case::array_with_crlf("[[foo.bar]] # first\r\nx = 1\r\n[[foo.bar]] # second\r\nx = 2\r\n")]
#[case::empty_array_elements("[[foo.bar]]\n[[foo.bar]]\n")]
#[case::array_under_dotted_parent(
    r#"foo.x = 1
[[foo.bar]]
y = 2
"#
)]
fn existing_table_headers_are_byte_identical(#[case] source: &str) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    assert_no_op(&mut doc, &["foo", "bar"]);
    assert_eq!(doc.as_str(), source);
}

#[rstest]
#[case::inline_parent(
    "foo = { bar = { x = 1 }, custom = 'keep' } # policy\n",
    "[foo] # policy\n"
)]
#[case::dotted_keys("foo.bar.x=1 # policy\n", "x=1 # policy\n")]
#[case::implicit_parent("[foo.bar.bash]\nx = 1\n", "[foo.bar.bash]\nx = 1\n")]
#[case::multiline_comments(
    r#"foo = { bar = { a = 1, # a
    # above b
    b = 2, # b
} }
"#,
    "a = 1 # a\n    # above b\n    b = 2 # b\n"
)]
#[case::interleaved_dotted_keys(
    "foo = { bar.x = 1, # x\n other = 3, # other\n bar.y = 2, # y\n}\n",
    "foo.other = 3 # other\n\n[foo.bar]\nx = 1 # x\ny = 2 # y\n"
)]
fn converts_inline_dotted_and_implicit_tables(#[case] source: &str, #[case] preserved: &str) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    let values = doc.read([] as [&str; 0]).unwrap();
    assert!(doc.ensure_toml_table_header(["foo", "bar"]).unwrap());
    assert!(doc.as_str().contains("[foo.bar]"));
    assert!(doc.as_str().contains(preserved), "{doc}");
    assert_eq!(doc.read([] as [&str; 0]).unwrap(), values);
    assert_no_op(&mut doc, &["foo", "bar"]);
}

#[rstest]
#[case::standalone(
    "# policy\nsettings = { x = 1 } # settings\n",
    vec!["settings"],
    "[settings]"
)]
#[case::empty_table(
    "settings = { # policy\n} # settings\n",
    vec!["settings"],
    "[settings]"
)]
#[case::ancestor(
    "# policy\nsettings = { child = { x = 1 } } # settings\n",
    vec!["settings", "child"],
    "[settings]"
)]
#[case::ancestor_with_empty_leaf(
    "# policy\nsettings = { child = {} } # settings\n",
    vec!["settings", "child"],
    "[settings]"
)]
#[case::dotted_key(
    "# policy\nfoo.settings = { x = 1 } # settings\n",
    vec!["foo", "settings"],
    "[foo.settings]"
)]
#[case::existing_table_header(
    r#"[foo]
# policy
settings = { x = 1 } # settings
"#,
    vec!["foo", "settings"],
    "[foo.settings]"
)]
#[case::array_element(
    r#"[[items]]
# policy
settings = { x = 1 } # settings
[[items]]
name = 'second'
"#,
    vec!["items", "0", "settings"],
    "[items.settings]"
)]
fn preserves_comments_around_expanded_inline_tables(
    #[case] source: &str,
    #[case] path: Vec<&str>,
    #[case] header: &str,
) {
    let values: toml::Value = toml::from_str(source).unwrap();
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    assert!(doc.ensure_toml_table_header(&path).unwrap());
    let expected = format!("# policy\n{header} # settings\n");
    assert!(
        doc.as_str().contains(&expected),
        "Expected comments around {header}:\n{doc}"
    );
    assert_eq!(doc.as_str().matches("# policy").count(), 1);
    assert_eq!(doc.as_str().matches("# settings").count(), 1);
    assert_eq!(toml::from_str::<toml::Value>(doc.as_str()).unwrap(), values);
    assert_no_op(&mut doc, &path);
}

#[rstest]
#[case::inline_parent("foo = { bar = [{ x = 1 }, { x = 2 }], other = { custom = 'keep' } }\n")]
#[case::dotted_parent("foo.bar = [{ x = 1 }, { x = 2 }]\nfoo.other = 3\n")]
#[case::existing_table_header(
    r#"[foo]
bar = [{ x = 1 }, { x = 2 }]
other = 3
"#
)]
#[case::interleaved_dotted_keys("foo.bar = [{ a.b = 1, c = 2, a.d = 3 }]\n")]
#[case::empty_elements("foo.bar = [{}, {}]\n")]
#[case::multiline_comments(
    r#"foo = { bar = [
{ x = 1, # x
y = 2, }, # first
{ x = 3 },
], other = 4 }
"#
)]
#[case::toml_values(
    "foo.bar = [{ date = 1979-05-27T07:32:00Z, number = 0xDEAD_BEEF, float = +inf }]\n"
)]
fn converts_existing_arrays_of_tables(#[case] source: &str) {
    let values: toml::Value = toml::from_str(source).unwrap();
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    assert!(doc.ensure_toml_table_header(["foo", "bar"]).unwrap());
    assert!(doc.as_str().contains("[[foo.bar]]"));
    assert_eq!(toml::from_str::<toml::Value>(doc.as_str()).unwrap(), values);
    assert_no_op(&mut doc, &["foo", "bar"]);
}

#[test]
fn array_conversion_keeps_inline_children_and_supports_ordinary_writes() {
    let mut doc = Document::from_str(
        "items = [{ name = 'a', leaf = {x=1}, nested = [{x=2}] }, { name = 'b' }]\n",
        FileType::Toml,
    )
    .unwrap();
    assert!(doc.ensure_toml_table_header(["items"]).unwrap());
    assert_eq!(
        doc.as_str(),
        r#"[[items]]
name = 'a'
leaf = {x=1}
nested = [{x=2}]

[[items]]
name = 'b'
"#
    );
    doc.put(["items", "1", "name"], "updated").unwrap();
    doc.push(["items"], json!({"name": "c"})).unwrap();
    assert_eq!(
        doc.read(["items"]).unwrap(),
        json!([
            {"name": "a", "leaf": {"x": 1}, "nested": [{"x": 2}]},
            {"name": "updated"},
            {"name": "c"},
        ])
    );
    assert_no_op(&mut doc, &["items"]);
}

#[rstest]
#[case::inline_array("items = [{ id = 1, settings = {x=1} }, { id = 2, settings = {x=2} }]\n")]
#[case::existing_array(
    r#"[[items]]
id = 1
settings = {x=1}
[[items]]
id = 2
settings = {x=2}
"#
)]
#[case::dotted_children(
    r#"[[items]]
settings.x = 1
[items.other]
y = 1
[[items]]
settings.x = 2
[items.other]
y = 2
"#
)]
#[case::implicit_children(
    r#"[[items]]
[items.settings.child]
x = 1
[[items]]
[items.settings.child]
x = 2
"#
)]
fn expands_tables_in_the_selected_array_element(
    #[case] source: &str,
    #[values("0", "1")] index: &str,
) {
    let values: toml::Value = toml::from_str(source).unwrap();
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    let path = ["items", index, "settings"];
    assert!(doc.ensure_toml_table_header(path).unwrap());
    assert_eq!(doc.as_str().matches("[items.settings]\n").count(), 1);
    assert_eq!(toml::from_str::<toml::Value>(doc.as_str()).unwrap(), values);
    assert_no_op(&mut doc, &path);
}

#[rstest]
#[case::inline_array("items = [{ id = 1 }, { id = 2 }]\n")]
#[case::existing_array(
    r#"[[items]]
id = 1
[[items]]
id = 2
"#
)]
fn creates_tables_in_existing_array_elements(#[case] source: &str, #[values(0, 1)] index: usize) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    let mut values = doc.read([] as [&str; 0]).unwrap();
    values["items"][index]["settings"] = json!({"nested": {}});
    let index = index.to_string();
    let path = ["items", &index, "settings", "nested"];
    assert!(doc.ensure_toml_table_header(path).unwrap());
    assert!(doc.as_str().contains("[items.settings.nested]"));
    assert!(!doc.as_str().contains("[items.settings]\n"));
    assert_eq!(doc.read([] as [&str; 0]).unwrap(), values);
    assert_no_op(&mut doc, &path);
}

#[test]
fn traverses_nested_arrays_and_keeps_unselected_children_inline() {
    let source = "items = [{ children = [{ settings = {x=1} }, { settings = {x=2} }], leaf = {y=3} }, { children = [] }]\n";
    let values: toml::Value = toml::from_str(source).unwrap();
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    let path = ["items", "0", "children", "1", "settings"];
    assert!(doc.ensure_toml_table_header(path).unwrap());
    assert!(doc.as_str().contains("[items.children.settings]"));
    assert!(doc.as_str().contains("settings = {x=1}"));
    assert!(doc.as_str().contains("leaf = {y=3}"));
    assert_eq!(toml::from_str::<toml::Value>(doc.as_str()).unwrap(), values);
    assert_no_op(&mut doc, &path);
}

#[rstest]
#[case::converts_inline_array("items = [{x=1}, {x=2}]\n", true)]
#[case::existing_array_is_unchanged(
    r#"[[items]] # first
x = 1
[[items]] # second
x = 2
"#,
    false
)]
fn can_target_an_array_element(#[case] source: &str, #[case] changed: bool) {
    let values: toml::Value = toml::from_str(source).unwrap();
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    assert_eq!(
        doc.ensure_toml_table_header(["items", "0"]).unwrap(),
        changed
    );
    assert_eq!(toml::from_str::<toml::Value>(doc.as_str()).unwrap(), values);
    if !changed {
        assert_eq!(doc.as_str(), source);
    }
    assert_no_op(&mut doc, &["items", "0"]);
}

#[rstest]
#[case::inline_array("items = [{ settings = {} }] # keep\n")]
#[case::existing_array("[[items]] # keep\nsettings = {}\n")]
fn rejects_invalid_array_indexes_without_changes(
    #[case] source: &str,
    #[values("-1", "one", "1", "18446744073709551616", "")] index: &str,
) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    assert!(matches!(
        doc.ensure_toml_table_header(["items", index, "settings"]),
        Err(Error::FilePathError(_))
    ));
    assert_eq!(doc.as_str(), source);
}

#[rstest]
#[case::uncommented("lints = { rust = { unknown_lints = 'allow', custom = 'deny' }, clippy = { pedantic = { level = 'warn', priority = -1 } }, other = { custom = 'allow' } }\n", vec![])]
#[case::commented(
    r#"# lint policy
lints = { rust = { unknown_lints = 'allow', custom = 'deny' }, clippy = {
    dbg_macro = "deny", # why dbg
    # above todo
    todo = "deny", # why todo
    pedantic = { level = 'warn', priority = -1 }, # group
    # final note
}, other = { custom = 'allow' } } # keep this note

[unrelated] # untouched
value   =   'keep' # value
"#,
    vec![
        "# lint policy\n[lints] # keep this note\n",
        "dbg_macro = \"deny\" # why dbg\n    # above todo\n    todo = \"deny\" # why todo\n",
        "pedantic = { level = 'warn', priority = -1 } # group\n    # final note\n",
        "[unrelated] # untouched\nvalue   =   'keep' # value\n",
    ]
)]
fn migration_keeps_values_and_unselected_leaf_tables_inline(
    #[case] source: &str,
    #[case] preserved: Vec<&str>,
) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    let values = doc.read([] as [&str; 0]).unwrap();
    assert!(
        !doc.put(["lints", "rust", "unknown_lints"], "allow")
            .unwrap()
    );
    for language in ["rust", "clippy"] {
        assert!(doc.ensure_toml_table_header(["lints", language]).unwrap());
    }
    assert!(
        doc.as_str()
            .contains("pedantic = { level = 'warn', priority = -1 }")
    );
    assert!(doc.as_str().contains("other = { custom = 'allow' }"));
    if preserved.is_empty() {
        assert_eq!(
            doc.as_str(),
            "lints.other = { custom = 'allow' }\n[lints.clippy]\npedantic = { level = 'warn', priority = -1 }\n\n[lints.rust]\nunknown_lints = 'allow'\ncustom = 'deny'\n"
        );
    }
    for text in preserved {
        assert!(doc.as_str().contains(text), "{doc}");
    }
    assert_eq!(doc.read([] as [&str; 0]).unwrap(), values);
    assert_no_op(&mut doc, &["lints", "rust"]);
    assert_no_op(&mut doc, &["lints", "clippy"]);
}

#[test]
fn nested_conversion_omits_empty_parent_headers() {
    let mut doc =
        Document::from_str("foo = { bar = { bash = { x = 1 } } }\n", FileType::Toml).unwrap();
    doc.ensure_toml_table_header(["foo", "bar", "bash"])
        .unwrap();
    assert_eq!(doc.as_str(), "[foo.bar.bash]\nx = 1\n");
    assert_no_op(&mut doc, &["foo", "bar", "bash"]);
}

#[test]
fn creates_missing_tables_beneath_inline_parents() {
    let mut doc =
        Document::from_str("foo = { bar = { x = 1 }, other = 2 }\n", FileType::Toml).unwrap();
    doc.ensure_toml_table_header(["foo", "bar", "bash"])
        .unwrap();
    assert_eq!(
        doc.read([] as [&str; 0]).unwrap(),
        json!({"foo": {"bar": {"x": 1, "bash": {}}, "other": 2}})
    );
    assert!(doc.as_str().contains("[foo.bar.bash]"));
    assert!(!doc.as_str().contains("[foo]\n"));
    assert!(!doc.as_str().contains("[foo.bar]\n"));
    assert_no_op(&mut doc, &["foo", "bar", "bash"]);
}

#[test]
fn preserves_toml_specific_values() {
    let source = "table = { date = 1979-05-27T07:32:00Z, number = 0xDEAD_BEEF, float = +inf, string = '''literal # text''' }\n";
    let before: toml::Value = toml::from_str(source).unwrap();
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    doc.ensure_toml_table_header(["table"]).unwrap();
    assert_eq!(toml::from_str::<toml::Value>(doc.as_str()).unwrap(), before);
    assert_no_op(&mut doc, &["table"]);
}

#[rstest]
#[case::existing_table_header("[foo]\nx = 1 # x\n")]
#[case::dotted_parent("foo.x = 1 # x\n")]
fn creates_tables_under_existing_parents(#[case] source: &str) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    doc.ensure_toml_table_header(["foo", "bar"]).unwrap();
    assert!(doc.as_str().contains("[foo.bar]"));
    assert_eq!(doc.read(["foo", "x"]).unwrap(), json!(1));
    assert_eq!(doc.read(["foo", "bar"]).unwrap(), json!({}));
    assert_no_op(&mut doc, &["foo", "bar"]);
}

#[rstest]
#[case::interleaved_dotted_keys(
    r#"a.x = 1
z = { a.x = 1, # ax
 b = 2, # b
 a.y = 3, # ay
}
a.y = 3"#
)]
#[case::multiline_string_with_crlf("s = '''\r\nline one\r\nline two\r\n'''\r\n")]
#[case::mixed_line_endings("[[items]] # first\r\nx = 1\n[[items]] # second\nx=2\n# footer")]
#[case::byte_order_mark("\u{feff}other = 1 # other\n")]
fn preserves_values_while_allowing_reformatting(#[case] source: &str) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    let mut values = doc.read([] as [&str; 0]).unwrap();
    values["new"] = json!({"table": {}});
    doc.ensure_toml_table_header(["new", "table"]).unwrap();
    assert_eq!(doc.read([] as [&str; 0]).unwrap(), values);
    assert_no_op(&mut doc, &["new", "table"]);
}

#[rstest]
#[case::dotted_numeric_and_empty_keys(vec!["a.b", "0", ""])]
#[case::keys_requiring_escaping(vec!["a]\n[evil", "quoted\"key"])]
fn path_segments_are_literal_table_keys(#[case] path: Vec<&str>) {
    let mut doc = Document::from_str("", FileType::Toml).unwrap();
    doc.ensure_toml_table_header(&path).unwrap();
    assert_eq!(doc.read(&path).unwrap(), json!({}));
    assert_eq!(
        doc.read([] as [&str; 0])
            .unwrap()
            .as_object()
            .unwrap()
            .len(),
        1
    );
    assert_no_op(&mut doc, &path);
}

#[rstest]
#[case::scalar_target("foo = 1\n", vec!["foo"])]
#[case::scalar_in_inline_parent("foo = { bar = 1 }\n", vec!["foo", "bar"])]
#[case::empty_array("foo = []\n", vec!["foo"])]
#[case::scalar_array("foo = [1, 2]\n", vec!["foo"])]
#[case::mixed_array("foo = [{}, 1]\n", vec!["foo"])]
#[case::array_of_arrays("foo = [[{}]]\n", vec!["foo"])]
#[case::empty_array_in_inline_parent("foo = { bar = [] }\n", vec!["foo", "bar"])]
#[case::index_into_empty_array("foo = []\n", vec!["foo", "0"])]
#[case::index_into_mixed_array("foo = [{}, 1]\n", vec!["foo", "0"])]
#[case::scalar_in_array_element("foo = [{ bar = 1 }] # keep on error\n", vec!["foo", "0", "bar"])]
#[case::scalar_ancestor("foo = { bar = 1 } # keep on error\n", vec!["foo", "bar", "bash"])]
fn rejects_conflicting_paths_without_changes(#[case] source: &str, #[case] path: Vec<&str>) {
    let mut doc = Document::from_str(source, FileType::Toml).unwrap();
    assert!(matches!(
        doc.ensure_toml_table_header(path),
        Err(Error::FilePathError(_))
    ));
    assert_eq!(doc.as_str(), source);
}

#[rstest]
#[case::json(FileType::Json, "{}")]
#[case::yaml(FileType::Yaml, "{}\n")]
fn rejects_other_formats(#[case] filetype: FileType, #[case] source: &str) {
    let mut doc = Document::from_str(source, filetype).unwrap();
    assert!(matches!(
        doc.ensure_toml_table_header(["table"]),
        Err(Error::FileCmdUsageError(_))
    ));
    assert_eq!(doc.as_str(), source);
}

#[rstest]
#[case::created("", "[foo.bar]\n")]
#[case::converted_table("foo = { bar = { x = 1 } }\n", "[foo.bar]\nx = 1\n")]
#[case::converted_array("foo = { bar = [{ x = 1 }] }\n", "[[foo.bar]]\nx = 1\n")]
fn created_and_converted_tables_are_saved(#[case] source: &str, #[case] expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, source).unwrap();
    let mut doc = Document::open(&path).unwrap();
    doc.ensure_toml_table_header(["foo", "bar"]).unwrap();
    doc.save().unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), expected);
}
