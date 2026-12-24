use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use line_count::classify::{self, Exclusion};
use line_count::git::{self, Entry, Result};
use line_count::sloc;

const USAGE: &str = "\
Counts Chromium's first-party C, C++ and Objective-C lines.

Usage: line-count [--manifest FILE] REPO [REVISION]

  REPO             Git repository holding the Chromium source
  REVISION         Commit to count (default: HEAD)
  --manifest FILE  Also write every counted file and its line count as TSV
";

struct Args {
    repo: PathBuf,
    revision: String,
    manifest: Option<PathBuf>,
}

/// Returns `None` if help was requested.
fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Option<Args>> {
    let mut manifest = None;
    let mut positional = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--manifest" => {
                manifest = Some(args.next().ok_or("--manifest needs a file name")?.into());
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown option {option}").into());
            }
            _ => positional.push(arg),
        }
    }
    let mut positional = positional.into_iter();
    let repo = positional.next().ok_or("REPO is required")?.into();
    let revision = positional.next().unwrap_or_else(|| "HEAD".to_owned());
    if positional.next().is_some() {
        return Err("too many arguments".into());
    }
    Ok(Some(Args {
        repo,
        revision,
        manifest,
    }))
}

#[derive(Default)]
struct Tally {
    files: u64,
    lines: u64,
}

impl Tally {
    fn add(&mut self, lines: u64) {
        self.files += 1;
        self.lines += lines;
    }
}

fn run(args: &Args) -> Result<()> {
    let commit = git::resolve(&args.repo, &args.revision)?;
    let mut candidates: Vec<Entry> = git::list(&args.repo, &commit)?;
    candidates.retain(|entry| classify::is_c_family(&entry.path));
    if candidates.is_empty() {
        return Err(format!("no C-family files in {commit}").into());
    }

    let mut counted: Vec<(String, u64)> = Vec::new();
    let mut groups: BTreeMap<String, Tally> = BTreeMap::new();
    let mut excluded: BTreeMap<Exclusion, Tally> = BTreeMap::new();
    let mut total = Tally::default();

    git::read_each(&args.repo, &candidates, |entry, source| {
        let lines = sloc::count(source);
        let exclusion = classify::exclude_by_path(&entry.path)
            .or_else(|| classify::is_generated(source).then_some(Exclusion::Generated));
        if let Some(reason) = exclusion {
            excluded.entry(reason).or_default().add(lines);
            return;
        }
        total.add(lines);
        let group = classify::group(&entry.path).to_owned();
        groups.entry(group).or_default().add(lines);
        counted.push((entry.path.clone(), lines));
    })?;

    if let Some(path) = &args.manifest {
        let mut out = BufWriter::new(File::create(path)?);
        writeln!(out, "# commit {commit}")?;
        for (path, lines) in &counted {
            writeln!(out, "{path}\t{lines}")?;
        }
        out.flush()?;
    }

    let mut out = std::io::stdout().lock();
    writeln!(out, "commit\t{commit}")?;
    writeln!(
        out,
        "baseline\t{} files\t{} lines",
        total.files, total.lines
    )?;
    writeln!(out, "10% target\t{} lines", total.lines.div_ceil(10))?;
    writeln!(out, "\nIncluded\tfiles\tlines")?;
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|a, b| b.1.lines.cmp(&a.1.lines).then_with(|| a.0.cmp(&b.0)));
    for (name, tally) in groups {
        writeln!(out, "{name}\t{}\t{}", tally.files, tally.lines)?;
    }
    writeln!(out, "\nExcluded\tfiles\tlines")?;
    for (reason, tally) in excluded {
        writeln!(out, "{}\t{}\t{}", reason.label(), tally.files, tally.lines)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("error: {error}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
