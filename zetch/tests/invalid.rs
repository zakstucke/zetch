mod common;

use common::{TmpDir, zetch};

/// A usage-error case: create `files` in a temp dir, run `zetch <args>` from that
/// dir, and expect a non-zero exit whose output mentions `err`.
///
/// Most of these errors come from the generic traverser, so checking a single
/// lang variant is enough (bar lang-specific special cases).
struct Case {
    desc: &'static str,
    args: Vec<&'static str>,
    files: Vec<(&'static str, &'static str)>,
    err: &'static str,
}

fn cases() -> Vec<Case> {
    vec![
        // Generic:
        Case {
            desc: "missing_file",
            args: vec!["read", "non_existant.json", "foo.bar"],
            files: vec![],
            err: "FileNotFound",
        },
        Case {
            desc: "invalid_path_dotdot",
            args: vec!["read", "foo.json", ".."],
            files: vec![("foo.json", "{}")],
            err: "FilePathError",
        },
        Case {
            desc: "invalid_path_symbols",
            args: vec!["read", "foo.json", "[]//"],
            files: vec![("foo.json", "{}")],
            err: "FilePathError",
        },
        Case {
            desc: "empty_path",
            args: vec!["read", "foo.json", ""],
            files: vec![("foo.json", "{}")],
            err: "FilePathError",
        },
        Case {
            desc: "dot_path",
            args: vec!["read", "foo.json", "."],
            files: vec![("foo.json", "{}")],
            err: "FilePathError",
        },
        // Read: missing path.
        Case {
            desc: "read_path_missing",
            args: vec!["read", "foo.json", "ree"],
            files: vec![("foo.json", "{}")],
            err: "FilePathError",
        },
        // Put: out of bounds array index (more than 1 past the end; one past is a push).
        Case {
            desc: "put_path_arr_oob",
            args: vec!["put", "foo.json", "ree.9", "foo"],
            files: vec![("foo.json", "{\"ree\": [1, 2, 3]}")],
            err: "FilePathError",
        },
        // Put: toml special case — putting a non-object into an array of tables.
        Case {
            desc: "put_toml_table_array_invalid_value",
            args: vec!["put", "foo.toml", "ree.0", "foo"],
            files: vec![("foo.toml", "[[ree]]\nfoo = 1\n\n[[ree]]\nfoo = 2")],
            err: "InvalidPutValue",
        },
    ]
}

#[test]
fn file_cmd_invalid() {
    for Case {
        desc,
        args,
        files,
        err,
    } in cases()
    {
        let dir = TmpDir::new();
        for (name, contents) in &files {
            dir.file(name, contents);
        }

        let out = zetch()
            .args(&args)
            .current_dir(dir.path())
            .output()
            .expect("failed to spawn zetch");

        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );

        assert!(
            !out.status.success(),
            "case '{desc}' unexpectedly succeeded; output:\n{combined}"
        );
        assert!(
            combined.contains(err),
            "case '{desc}': expected error '{err}' in output, got:\n{combined}"
        );
    }
}
