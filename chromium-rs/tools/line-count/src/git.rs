//! Reads files straight from a git commit, so no checkout is needed.

use std::error::Error;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub object: String,
    pub path: String,
}

fn git(repo: &Path) -> Command {
    let mut command = Command::new("git");
    // Fail on missing objects instead of downloading them one at a time.
    command.arg("-C").arg(repo).env("GIT_NO_LAZY_FETCH", "1");
    command
}

/// Resolves `revision` to a full commit ID.
pub fn resolve(repo: &Path, revision: &str) -> Result<String> {
    let output = git(repo)
        .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
        .arg(format!("{revision}^{{commit}}"))
        .output()?;
    if !output.status.success() {
        return Err(format!("no commit {revision:?} in {}", repo.display()).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// Lists the regular files in `commit`, in git's path order.
pub fn list(repo: &Path, commit: &str) -> Result<Vec<Entry>> {
    let output = git(repo)
        .args(["ls-tree", "-r", "-z", "--full-tree", commit])
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err("git ls-tree failed".into());
    }
    let mut entries = Vec::new();
    for record in output.stdout.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let record = String::from_utf8_lossy(record);
        let (meta, path) = record.split_once('\t').ok_or("bad ls-tree record")?;
        let mut fields = meta.split(' ');
        let mode = fields.next().unwrap_or_default();
        let object = fields.nth(1).ok_or("bad ls-tree record")?;
        // Skips symbolic links (120000) and submodules (160000).
        if mode.starts_with("100") {
            entries.push(Entry {
                object: object.to_owned(),
                path: path.to_owned(),
            });
        }
    }
    Ok(entries)
}

/// Calls `visit` with the contents of each entry, in order.
pub fn read_each(
    repo: &Path,
    entries: &[Entry],
    mut visit: impl FnMut(&Entry, &[u8]),
) -> Result<()> {
    let mut child = git(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let stdin = child.stdin.take().ok_or("no stdin")?;
    let mut stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);

    let read = thread::scope(|scope| -> Result<()> {
        // Requests are written from another thread so that neither pipe can
        // fill up and block both processes. If reading stops early, dropping
        // `stdout` ends git, which in turn ends this thread.
        scope.spawn(move || {
            let mut stdin = BufWriter::new(stdin);
            for entry in entries {
                if writeln!(stdin, "{}", entry.object).is_err() {
                    return;
                }
            }
        });
        let mut contents = Vec::new();
        let result = entries.iter().try_for_each(|entry| {
            read_blob(&mut stdout, entry, &mut contents)?;
            visit(entry, &contents);
            Ok(())
        });
        drop(stdout);
        result
    });
    let status = child.wait()?;
    read?;
    if !status.success() {
        return Err("git cat-file failed".into());
    }
    Ok(())
}

fn read_blob(stdout: &mut impl BufRead, entry: &Entry, contents: &mut Vec<u8>) -> Result<()> {
    let mut header = String::new();
    stdout.read_line(&mut header)?;
    let size: usize = match header.split_whitespace().collect::<Vec<_>>()[..] {
        [_, "blob", size] => size.parse()?,
        _ => return Err(format!("cannot read {}: {}", entry.path, header.trim()).into()),
    };
    // One extra byte for the newline git adds after the contents.
    contents.resize(size + 1, 0);
    stdout.read_exact(contents)?;
    contents.pop();
    Ok(())
}
