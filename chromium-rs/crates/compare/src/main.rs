// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Compares the ports with Chromium's compiled C++.
//!
//! Both sides get the same generated inputs and describe their results as text.
//! Any difference in the text is a mismatch. The C++ side is one program per
//! crate, built by `tools/cpp-compare/build.sh`.

mod components;
mod input;
mod output;

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use components::{Component, COMPONENTS};
use input::{In, Rng};
use output::Out;

const USAGE: &str = "\
usage: compare --drivers DIR [options] [CRATE...]

  --drivers DIR    directory with the C++ drivers built by build.sh
  --cases N        inputs per crate (default 100000)
  --seed N         first seed (default 1); input I uses seed N + I
  --jobs N         batches to run at the same time (default 4)
  --show N         mismatches to print per crate (default 3)
  --verbose        print the full text of both results
  --list           list the crates and exit";

/// Inputs per run of a driver.
const BATCH: u64 = 1000;

struct Options {
    drivers: PathBuf,
    cases: u64,
    seed: u64,
    jobs: u64,
    show: usize,
    verbose: bool,
    crates: Vec<String>,
}

fn parse_options() -> Result<Option<Options>, String> {
    let mut options = Options {
        drivers: PathBuf::new(),
        cases: 100_000,
        seed: 1,
        jobs: 4,
        show: 3,
        verbose: false,
        crates: Vec::new(),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        let number = |text: String| {
            text.parse::<u64>()
                .map_err(|_| format!("not a number: {text}"))
        };
        match arg.as_str() {
            "--drivers" => options.drivers = value()?.into(),
            "--cases" => options.cases = number(value()?)?,
            "--seed" => options.seed = number(value()?)?,
            "--jobs" => options.jobs = number(value()?)?.max(1),
            "--show" => options.show = number(value()?)? as usize,
            "--verbose" => options.verbose = true,
            "--list" => {
                COMPONENTS.iter().for_each(|c| println!("{}", c.name));
                return Ok(None);
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(None);
            }
            name if COMPONENTS.iter().any(|c| c.name == name) => options.crates.push(arg),
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    if options.drivers.as_os_str().is_empty() {
        return Err("--drivers is required".into());
    }
    Ok(Some(options))
}

/// Runs the port. A panic is a result like any other.
fn run_rust(component: &Component, data: &[u8]) -> (String, bool) {
    catch_unwind(AssertUnwindSafe(|| {
        let mut out = Out::default();
        (component.run)(&mut In::new(data), &mut out);
        out.into_parts()
    }))
    .unwrap_or_else(|_| ("PANIC\n".into(), false))
}

/// Splits driver output into records of a 32-bit length and that many bytes.
fn records(mut data: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    while let Some((head, rest)) = data.split_first_chunk::<4>() {
        let Some((text, rest)) = rest.split_at_checked(u32::from_le_bytes(*head) as usize) else {
            break;
        };
        out.push(String::from_utf8_lossy(text).into_owned());
        data = rest;
    }
    out
}

/// Runs the C++ driver on all inputs. If it crashes, the crash becomes the
/// result of that input, and the driver is started again for the next one.
fn run_cpp(driver: &Path, file: &Path, inputs: &[Vec<u8>]) -> Result<Vec<String>, String> {
    let mut data = Vec::new();
    for input in inputs {
        data.extend_from_slice(&(input.len() as u32).to_le_bytes());
        data.extend_from_slice(input);
    }
    std::fs::write(file, data).map_err(|e| format!("{}: {e}", file.display()))?;

    let mut results = Vec::new();
    while results.len() < inputs.len() {
        let output = Command::new(driver)
            .arg(file)
            .arg(results.len().to_string())
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{}: {e}", driver.display()))?;
        results.extend(records(&output.stdout));
        if output.status.success() {
            if results.len() != inputs.len() {
                return Err(format!("{}: wrong number of results", driver.display()));
            }
        } else if results.len() < inputs.len() {
            let log = String::from_utf8_lossy(&output.stderr);
            let reason = log
                .lines()
                .find(|l| l.contains("runtime error") || l.contains("ERROR: AddressSanitizer"))
                .map_or_else(|| output.status.to_string(), str::to_owned);
            // Process ids and addresses differ between runs.
            let reason = reason.split("==").last().unwrap_or_default();
            let reason = reason.split(" on address").next().unwrap_or_default();
            let reason: Vec<&str> = reason
                .split(' ')
                .filter(|word| !word.starts_with("0x"))
                .collect();
            let reason = reason.join(" ");
            results.push(format!("CRASH {reason}\n"));
        }
    }
    Ok(results)
}

struct Mismatch {
    seed: u64,
    input: Vec<u8>,
    rust: String,
    cpp: String,
}

/// The first line that differs. Its field name is used to group mismatches.
fn first_difference(rust: &str, cpp: &str) -> (usize, String, String) {
    let mut rust = rust.lines();
    let mut cpp = cpp.lines();
    for line in 1.. {
        match (rust.next(), cpp.next()) {
            (None, None) => break,
            (a, b) if a != b => {
                let text = |l: Option<&str>| l.unwrap_or("(end)").to_owned();
                return (line, text(a), text(b));
            }
            _ => {}
        }
    }
    (0, String::new(), String::new())
}

fn group(mismatch: &Mismatch) -> String {
    let (_, rust, cpp) = first_difference(&mismatch.rust, &mismatch.cpp);
    let name = |text: &str| -> String {
        if text.starts_with("CRASH") {
            text.to_owned()
        } else {
            text.split('=').next().unwrap_or_default().to_owned()
        }
    };
    let (rust, cpp) = (name(&rust), name(&cpp));
    if rust == cpp {
        rust
    } else {
        format!("Rust {rust}, C++ {cpp}")
    }
}

/// Removes parts of the input for as long as a mismatch of the same kind
/// remains.
fn shrink(component: &Component, driver: &Path, file: &Path, mismatch: Mismatch) -> Mismatch {
    let wanted = group(&mismatch);
    let mut best = mismatch;
    let mut size = best.input.len() / 2;
    let mut tries = 0;
    while size > 0 && tries < 2000 {
        let mut at = 0;
        while at < best.input.len() && tries < 2000 {
            tries += 1;
            let mut input = best.input.clone();
            input.drain(at..(at + size).min(input.len()));
            let (rust, _) = run_rust(component, &input);
            let cpp = run_cpp(driver, file, std::slice::from_ref(&input))
                .ok()
                .and_then(|mut r| r.pop())
                .unwrap_or_default();
            let candidate = Mismatch {
                seed: best.seed,
                input,
                rust,
                cpp,
            };
            if candidate.rust != candidate.cpp && group(&candidate) == wanted {
                best = candidate;
            } else {
                at += size;
            }
        }
        size /= 2;
    }
    best
}

fn print_mismatch(mismatch: &Mismatch, verbose: bool) {
    let hex: String = mismatch.input.iter().map(|b| format!("{b:02x}")).collect();
    let (line, rust, cpp) = first_difference(&mismatch.rust, &mismatch.cpp);
    println!("  seed {}", mismatch.seed);
    println!("    input {hex}");
    println!("    text  {}", mismatch.input.escape_ascii());
    println!("    line {line}: Rust {rust}");
    println!("    line {line}: C++  {cpp}");
    if verbose {
        println!("--- Rust\n{}--- C++\n{}", mismatch.rust, mismatch.cpp);
    }
}

/// Compares one crate. Returns the number of mismatches.
fn compare(component: &Component, options: &Options) -> Result<u64, String> {
    let driver = options.drivers.join(component.driver);
    let next = AtomicU64::new(0);
    let accepted = AtomicU64::new(0);
    let undefined = AtomicU64::new(0);
    let groups: Mutex<BTreeMap<String, (u64, Mismatch)>> = Mutex::default();
    let temp = |job: u64| {
        std::env::temp_dir().join(format!(
            "compare-{}-{}-{job}",
            component.name,
            std::process::id()
        ))
    };
    let worker = |job: u64| -> Result<(), String> {
        loop {
            let first = next.fetch_add(BATCH, Ordering::Relaxed);
            if first >= options.cases {
                return Ok(());
            }
            let seeds: Vec<u64> = (first..(first + BATCH).min(options.cases))
                .map(|i| options.seed.wrapping_add(i))
                .collect();
            let inputs: Vec<Vec<u8>> = seeds
                .iter()
                .map(|&seed| (component.generate)(&mut Rng::new(seed)))
                .collect();
            let cpp_results = run_cpp(&driver, &temp(job), &inputs)?;
            for ((seed, input), cpp) in seeds.into_iter().zip(inputs).zip(cpp_results) {
                let (rust, ok) = run_rust(component, &input);
                accepted.fetch_add(ok.into(), Ordering::Relaxed);
                if rust != cpp {
                    let is_undefined = |parts: &&[&str]| parts.iter().all(|p| cpp.contains(p));
                    if cpp.starts_with("CRASH")
                        && !rust.starts_with("PANIC")
                        && component.undefined.iter().any(is_undefined)
                    {
                        undefined.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    let mismatch = Mismatch {
                        seed,
                        input,
                        rust,
                        cpp,
                    };
                    let mut groups = groups.lock().map_err(|e| e.to_string())?;
                    match groups.entry(group(&mismatch)) {
                        Entry::Vacant(entry) => {
                            entry.insert((1, mismatch));
                        }
                        Entry::Occupied(mut entry) => {
                            let (count, example) = entry.get_mut();
                            *count += 1;
                            // Keep the lowest seed, so that reports repeat.
                            if seed < example.seed {
                                *example = mismatch;
                            }
                        }
                    }
                }
            }
        }
    };
    let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..options.jobs)
            .map(|job| scope.spawn(move || worker(job)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Err("worker panicked".into())))
            .collect()
    });
    // A crate that could not be compared must not be reported as matching.
    results.into_iter().collect::<Result<(), String>>()?;
    let groups = groups.into_inner().map_err(|e| e.to_string())?;
    let count = groups.values().map(|(count, _)| count).sum();
    let accepted = accepted.into_inner();
    println!(
        "{}: {} inputs, {accepted} accepted, {count} mismatches, {} undefined in C++",
        component.name,
        options.cases,
        undefined.into_inner(),
    );
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
    for (index, (name, (count, example))) in groups.into_iter().enumerate() {
        println!("  {count} x {name}");
        if index < options.show {
            let example = shrink(component, &driver, &temp(0), example);
            print_mismatch(&example, options.verbose);
        }
    }
    for job in 0..options.jobs {
        // The file does not exist if the job had nothing to do.
        let _ = std::fs::remove_file(temp(job));
    }
    Ok(count)
}

fn main() -> ExitCode {
    let options = match parse_options() {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // Panics in a port are reported as mismatches.
    std::panic::set_hook(Box::new(|_| {}));
    let mut total = 0;
    for component in COMPONENTS {
        if options.crates.is_empty() || options.crates.iter().any(|c| c == component.name) {
            match compare(component, &options) {
                Ok(count) => total += count,
                Err(message) => {
                    eprintln!("{}: {message}", component.name);
                    return ExitCode::from(2);
                }
            }
        }
    }
    if total == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
