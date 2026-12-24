//! Runs the program against a small git repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn repo(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q"]);
    for (path, contents) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "test"]);
    root
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_line-count"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn counts_a_commit_and_writes_a_manifest() {
    let repo = repo(
        "counts",
        &[
            ("base/a.cc", "// c\nint a;\nint b;\n"),
            ("base/a_unittest.cc", "int t;\n"),
            ("base/empty.h", ""),
            ("base/gen.h", "// Automatically generated.\nint g;\n"),
            ("net/naïve file.h", "int n;"),
            ("third_party/blink/renderer/core/x.cc", "int x;\n"),
            ("third_party/zlib/z.c", "int z;\nint y;\n"),
            ("tools/t.cc", "int t;\n"),
            ("README.md", "int no;\n"),
        ],
    );
    // Uncommitted edits must not affect the count.
    fs::write(repo.join("base/a.cc"), "").unwrap();

    let manifest = repo.join("manifest.tsv");
    let output = run(&[
        "--manifest",
        manifest.to_str().unwrap(),
        repo.to_str().unwrap(),
    ]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{stdout}");
    for line in [
        "baseline\t4 files\t4 lines",
        "10% target\t1 lines",
        "base\t2\t2",
        "third_party/blink/renderer/core\t1\t1",
        "third-party\t1\t2",
        "build tools\t1\t1",
        "tests, fuzzers and mocks\t1\t1",
        "generated\t1\t1",
    ] {
        assert!(
            stdout.lines().any(|l| l == line),
            "missing {line:?}:\n{stdout}"
        );
    }

    let manifest = fs::read_to_string(manifest).unwrap();
    let files: Vec<_> = manifest.lines().skip(1).collect();
    assert_eq!(
        files,
        [
            "base/a.cc\t2",
            "base/empty.h\t0",
            "net/naïve file.h\t1",
            "third_party/blink/renderer/core/x.cc\t1",
        ]
    );
}

#[test]
fn reports_errors() {
    let repo = repo("errors", &[("a.txt", "x")]);
    let repo = repo.to_str().unwrap();
    assert_eq!(run(&[]).status.code(), Some(2));
    assert_eq!(run(&["--bogus", repo]).status.code(), Some(2));
    assert_eq!(run(&[repo, "no-such-commit"]).status.code(), Some(1));
    assert_eq!(run(&[repo]).status.code(), Some(1));
    assert_eq!(run(&["--help"]).status.code(), Some(0));
}
