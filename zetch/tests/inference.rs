mod common;

use common::{TmpDir, run_ok};

enum Src {
    File {
        name: &'static str,
        contents: &'static str,
    },
    Inline(&'static str),
}

struct Case {
    desc: &'static str,
    /// args after the source.
    args: Vec<&'static str>,
    src: Src,
    expected: &'static str,
}

fn file(
    desc: &'static str,
    args: &[&'static str],
    name: &'static str,
    contents: &'static str,
    expected: &'static str,
) -> Case {
    Case {
        desc,
        args: args.to_vec(),
        src: Src::File { name, contents },
        expected,
    }
}

fn inline(
    desc: &'static str,
    args: &[&'static str],
    contents: &'static str,
    expected: &'static str,
) -> Case {
    Case {
        desc,
        args: args.to_vec(),
        src: Src::Inline(contents),
        expected,
    }
}

fn cases() -> Vec<Case> {
    let mut v = vec![];

    // Auto inference based on the filename extension:
    for (ext, cont) in [
        ("json", "{\"ree\": \"roo\"}"),
        ("toml", "ree = \"roo\""),
        ("yaml", "ree: roo"),
        // yml should work too:
        ("yml", "ree: roo"),
    ] {
        v.push(file(
            "infer_by_name",
            &["ree"],
            leak(&format!("foo.{ext}")),
            cont,
            "roo",
        ));
    }

    // Auto inference based on only one filetype successfully decoding the content
    // (yaml is a superset of json, so json can't be inferred this way):
    v.push(file(
        "infer_by_content_toml",
        &["ree.bar"],
        "arb_filename",
        "[ree]\nbar = \"roo\"",
        "roo",
    ));
    v.push(file(
        "infer_by_content_yaml",
        &["ree.bar"],
        "arb_filename",
        "ree:\n  bar: roo",
        "roo",
    ));

    // Manual type specification (unknown filename):
    for (ext, cont) in [
        ("json", "{\"ree\": \"roo\"}"),
        ("toml", "ree = \"roo\""),
        ("yaml", "ree: roo"),
        ("yml", "ree: roo"),
    ] {
        v.push(file(
            "manual_type",
            &["ree", leak(&format!("--{ext}"))],
            "arb_filename",
            cont,
            "roo",
        ));
    }

    // Inline content: auto inference based on only one filetype decoding:
    v.push(inline(
        "inline_infer_toml",
        &["ree.bar"],
        "[ree]\nbar = \"roo\"",
        "roo",
    ));
    v.push(inline(
        "inline_infer_yaml",
        &["ree.bar"],
        "ree:\n  bar: roo",
        "roo",
    ));

    // Inline content: manual type specification:
    for (ext, cont) in [
        ("json", "{\"ree\": \"roo\"}"),
        ("toml", "ree = \"roo\""),
        ("yaml", "ree: roo"),
        ("yml", "ree: roo"),
    ] {
        v.push(inline(
            "inline_manual_type",
            &["ree", leak(&format!("--{ext}"))],
            cont,
            "roo",
        ));
    }

    v
}

/// Small helper to get a `&'static str` from a computed string (test-only).
fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

#[test]
fn file_cmd_inference() {
    for Case {
        desc,
        args,
        src,
        expected,
    } in cases()
    {
        let dir = TmpDir::new();
        let (source_arg, file_check): (String, Option<(std::path::PathBuf, &'static str)>) =
            match src {
                Src::File { name, contents } => {
                    let path = dir.file(name, contents);
                    (path.to_str().unwrap().to_string(), Some((path, contents)))
                }
                Src::Inline(contents) => (contents.to_string(), None),
            };

        let mut full = vec!["read", source_arg.as_str()];
        full.extend_from_slice(&args);
        let out = run_ok(&full);

        assert_eq!(out, expected, "inference case '{desc}' args={args:?}");

        // A file source must not be modified by a read:
        if let Some((path, contents)) = file_check {
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                contents,
                "inference '{desc}' changed the file"
            );
        }
    }
}
