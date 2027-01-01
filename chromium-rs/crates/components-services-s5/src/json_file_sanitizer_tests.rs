// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `json_file_sanitizer`. The C++ tests run the work on the extension
//! file task runner and wait with a run loop. Here `ImmediateRunner` runs the
//! work when it is posted, and `run_until_idle` runs the replies.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

use crate::json_file_sanitizer::{
    write_json_with_pretty_print, Callback, Error, JsonFileSanitizer, SequencedTaskRunner,
};
use chromium_base::value::Value;

/// Runs each task when it is posted, and queues the replies.
#[derive(Default)]
struct ImmediateRunner {
    tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl ImmediateRunner {
    /// Runs the queued tasks until none is left.
    fn run_until_idle(&self) {
        loop {
            let task = self.tasks.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

impl SequencedTaskRunner for ImmediateRunner {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back(task);
    }

    fn post_task_and_reply_with_result(
        &self,
        work: Box<dyn FnOnce() -> Result<(), Error>>,
        reply: Box<dyn FnOnce(Result<(), Error>)>,
    ) {
        let result = work();
        self.tasks
            .borrow_mut()
            .push_back(Box::new(move || reply(result)));
    }
}

/// A directory that is removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!(
            "json-file-sanitizer-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create the test directory");
        TempDir(path)
    }

    fn path(&self, file_name: &str) -> PathBuf {
        self.0.join(file_name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Creates and starts a sanitizer, and runs it to its end. Returns the status
/// that the callback reported.
fn sanitize(paths: &BTreeSet<PathBuf>) -> Option<Result<(), Error>> {
    let runner = Rc::new(ImmediateRunner::default());
    let status: Rc<Cell<Option<Result<(), Error>>>> = Rc::new(Cell::new(None));
    let status_in_callback = Rc::clone(&status);
    let callback: Callback = Box::new(move |result| status_in_callback.set(Some(result)));
    let sanitizer =
        JsonFileSanitizer::create_and_start(paths, callback, runner.clone(), runner.as_ref());
    runner.run_until_idle();
    drop(sanitizer);
    status.get()
}

#[test]
fn no_files_provided() {
    assert_eq!(sanitize(&BTreeSet::new()), Some(Ok(())));
}

#[test]
fn valid_case() {
    let dir = TempDir::new("valid");
    let paths: BTreeSet<PathBuf> = (0..10).map(|i| dir.path(&format!("test{i}"))).collect();
    for path in &paths {
        std::fs::write(path, "{\"hello\":\"bonjour\"}").expect("write the test file");
    }
    assert_eq!(sanitize(&paths), Some(Ok(())));
    for path in &paths {
        let size = std::fs::metadata(path)
            .expect("the file is still there")
            .len();
        assert!(size > 0);
    }
}

#[test]
fn missing_json_file() {
    let dir = TempDir::new("missing");
    let good = dir.path("i_exists");
    std::fs::write(&good, "{\"hello\":\"bonjour\"}").expect("write the test file");
    let missing = dir.path("i_don_t_exist");
    let paths: BTreeSet<PathBuf> = [good, missing].into_iter().collect();
    assert_eq!(sanitize(&paths), Some(Err(Error::FileReadError)));
}

#[test]
fn invalid_json() {
    let dir = TempDir::new("invalid");
    let good = dir.path("good.json");
    std::fs::write(&good, "{\"hello\":\"bonjour\"}").expect("write the test file");
    let bad = dir.path("bad.json");
    std::fs::write(&bad, "sjkdsk;'<?js").expect("write the test file");
    let paths: BTreeSet<PathBuf> = [good, bad].into_iter().collect();
    assert_eq!(sanitize(&paths), Some(Err(Error::DecodingError)));
}

#[test]
fn comments_are_accepted_and_the_file_is_rewritten_pretty() {
    let dir = TempDir::new("comments");
    let path = dir.path("commented.json");
    std::fs::write(&path, "// a comment\n{\"hello\": \"bonjour\"}").expect("write the test file");
    let paths: BTreeSet<PathBuf> = [path.clone()].into_iter().collect();
    assert_eq!(sanitize(&paths), Some(Ok(())));
    let contents = std::fs::read_to_string(&path).expect("the file is still there");
    assert_eq!(contents, "{\n   \"hello\": \"bonjour\"\n}\n");
}

#[test]
fn a_list_in_the_file_is_in_the_pretty_format() {
    let value = Value::from_json("{\"a\":[1,\"x\"],\"b\":{},\"c\":[]}").expect("valid JSON");
    assert_eq!(
        write_json_with_pretty_print(&value, 200).as_deref(),
        Some("{\n   \"a\": [ 1, \"x\" ],\n   \"b\": {\n   },\n   \"c\": [  ]\n}\n")
    );
}

#[test]
fn deep_nesting_is_refused_by_the_writer() {
    // Three containers nest here. `max_depth` counts the top level, so the
    // writer needs 4 for them.
    let value = Value::from_json("{\"a\":[[1]]}").expect("valid JSON");
    assert_eq!(write_json_with_pretty_print(&value, 3), None);
    assert!(write_json_with_pretty_print(&value, 4).is_some());
}
