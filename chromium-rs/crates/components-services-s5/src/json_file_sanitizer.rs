// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/json_file_sanitizer.{h,cc}`.
//!
//! Each file is read, deleted, parsed with the Chromium extension options
//! (comments and newlines in strings), and written back pretty-printed. The
//! work runs on the runner that the caller gives (`SequencedTaskRunner`), and
//! the result is replied on the current runner.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::value::{JsonOptions, Value};

/// `json_internal::kAbsoluteMaxDepth`: the deepest nesting the writer accepts.
const ABSOLUTE_MAX_DEPTH: usize = 200;

/// `JsonFileSanitizer::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    FileReadError,
    FileDeleteError,
    DecodingError,
    SerializingError,
    FileWriteError,
}

/// `JsonFileSanitizer::Callback`: gets the final status.
pub type Callback = Box<dyn FnOnce(Result<(), Error>)>;

/// The task runner calls of the C++ class.
pub trait SequencedTaskRunner {
    /// `PostTask` on this sequence.
    fn post_task(&self, task: Box<dyn FnOnce()>);

    /// `PostTaskAndReplyWithResult`: runs `work` on this runner, then runs
    /// `reply` with its result on the sequence that posted it.
    fn post_task_and_reply_with_result(
        &self,
        work: Box<dyn FnOnce() -> Result<(), Error>>,
        reply: Box<dyn FnOnce(Result<(), Error>)>,
    );
}

/// `extensions::JsonFileSanitizer`. The sanitizer must be kept alive until the
/// callback runs; dropping it cancels the replies that are not yet run.
pub struct JsonFileSanitizer {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    /// `remaining_callbacks_`: the files whose reply is still due.
    remaining_callbacks: usize,
    /// `callback_`: taken out before it runs.
    callback: Option<Callback>,
    /// `io_task_runner_`.
    io_task_runner: Rc<dyn SequencedTaskRunner>,
    /// Set by `ReportError`: `InvalidateWeakPtrs()`.
    weak_pointers_valid: bool,
}

impl JsonFileSanitizer {
    /// `CreateAndStart`. `current_task_runner` is the current default sequence,
    /// where the callback runs when no file is given.
    pub fn create_and_start(
        file_paths: &BTreeSet<PathBuf>,
        callback: Callback,
        io_task_runner: Rc<dyn SequencedTaskRunner>,
        current_task_runner: &dyn SequencedTaskRunner,
    ) -> Box<Self> {
        let sanitizer = Box::new(Self {
            inner: Rc::new(RefCell::new(Inner {
                remaining_callbacks: 0,
                callback: Some(callback),
                io_task_runner,
                weak_pointers_valid: true,
            })),
        });
        sanitizer.start(file_paths, current_task_runner);
        sanitizer
    }

    /// `Start`. The paths are processed in the order of `std::set<FilePath>`,
    /// which compares the bytes of the path.
    fn start(&self, file_paths: &BTreeSet<PathBuf>, current_task_runner: &dyn SequencedTaskRunner) {
        let weak = Rc::downgrade(&self.inner);
        if file_paths.is_empty() {
            current_task_runner.post_task(Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    report_success(&inner);
                }
            }));
            return;
        }
        let mut paths: Vec<&PathBuf> = file_paths.iter().collect();
        paths.sort_by(|a, b| a.as_os_str().as_bytes().cmp(b.as_os_str().as_bytes()));

        let io_task_runner = {
            let mut inner = self.inner.borrow_mut();
            inner.remaining_callbacks = file_paths.len();
            Rc::clone(&inner.io_task_runner)
        };
        for path in paths {
            let path = path.clone();
            let weak = weak.clone();
            io_task_runner.post_task_and_reply_with_result(
                Box::new(move || process_file(&path)),
                Box::new(move |result| {
                    if let Some(inner) = weak.upgrade() {
                        on_processed_file(&inner, result);
                    }
                }),
            );
        }
    }
}

/// `ProcessFile`. Reads the file and deletes it; the read result decides the
/// error before the delete result does. Then the JSON is rewritten.
pub fn process_file(path: &Path) -> Result<(), Error> {
    let contents = std::fs::read(path);
    let delete_success = std::fs::remove_file(path).is_ok();
    let Ok(contents) = contents else {
        return Err(Error::FileReadError);
    };
    if !delete_success {
        return Err(Error::FileDeleteError);
    }
    let result = std::str::from_utf8(&contents)
        .ok()
        .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS));
    let dict = match result {
        Some(value) if value.as_dict().is_some() => value,
        _ => return Err(Error::DecodingError),
    };
    let Some(json_string) = write_json_with_pretty_print(&dict, ABSOLUTE_MAX_DEPTH) else {
        return Err(Error::SerializingError);
    };
    if std::fs::write(path, json_string).is_err() {
        return Err(Error::FileWriteError);
    }
    Ok(())
}

/// `OnProcessedFile`.
fn on_processed_file(inner: &Rc<RefCell<Inner>>, result: Result<(), Error>) {
    if !inner.borrow().weak_pointers_valid {
        return;
    }
    match result {
        Ok(()) => {
            let done = {
                let mut state = inner.borrow_mut();
                state.remaining_callbacks = state.remaining_callbacks.wrapping_sub(1);
                state.remaining_callbacks == 0
            };
            if done {
                report_success(inner);
            }
        }
        Err(error) => report_error(inner, error),
    }
}

/// `ReportSuccess`.
fn report_success(inner: &Rc<RefCell<Inner>>) {
    run_callback(inner, Ok(()));
}

/// `ReportError`: the later replies are dropped, as `InvalidateWeakPtrs` does.
fn report_error(inner: &Rc<RefCell<Inner>>, error: Error) {
    inner.borrow_mut().weak_pointers_valid = false;
    run_callback(inner, Err(error));
}

/// Runs the callback with no borrow held, since it may drop the sanitizer.
fn run_callback(inner: &Rc<RefCell<Inner>>, result: Result<(), Error>) {
    let callback = inner.borrow_mut().callback.take();
    if let Some(callback) = callback {
        callback(result);
    }
}

/// `base::WriteJsonWithOptions` with `OPTIONS_PRETTY_PRINT`. The text ends with
/// a newline. Returns `None` when the value is nested deeper than `max_depth`.
pub fn write_json_with_pretty_print(value: &Value, max_depth: usize) -> Option<String> {
    let mut out = String::new();
    // `max_depth` includes the top level, which is where writing starts.
    write_node(value, 0, max_depth.saturating_sub(1), &mut out)?;
    out.push('\n');
    Some(out)
}

/// `JSONWriter::BuildJSONString` for one node. Indentation is three spaces a
/// level, as in C++.
fn write_node(
    value: &Value,
    indent_depth: usize,
    max_depth: usize,
    out: &mut String,
) -> Option<()> {
    match value {
        Value::Dict(dict) => {
            if max_depth == 0 {
                return None;
            }
            let max_depth = max_depth - 1;
            out.push('{');
            out.push('\n');
            let mut first = true;
            for (key, member) in dict {
                if !first {
                    out.push(',');
                    out.push('\n');
                }
                indent_line(indent_depth + 1, out);
                out.push_str(&Value::String(key.clone()).to_json());
                out.push(':');
                out.push(' ');
                write_node(member, indent_depth + 1, max_depth, out)?;
                first = false;
            }
            if !first {
                out.push('\n');
            }
            indent_line(indent_depth, out);
            out.push('}');
        }
        Value::List(list) => {
            if max_depth == 0 {
                return None;
            }
            let max_depth = max_depth - 1;
            out.push('[');
            out.push(' ');
            let mut first = true;
            for member in list {
                if !first {
                    out.push(',');
                    out.push(' ');
                }
                write_node(member, indent_depth, max_depth, out)?;
                first = false;
            }
            out.push(' ');
            out.push(']');
        }
        scalar => out.push_str(&scalar.to_json()),
    }
    Some(())
}

fn indent_line(depth: usize, out: &mut String) {
    for _ in 0..depth * 3 {
        out.push(' ');
    }
}
