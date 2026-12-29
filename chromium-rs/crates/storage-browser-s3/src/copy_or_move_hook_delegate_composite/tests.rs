// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `copy_or_move_hook_delegate_composite_unittest.cc`. The C++ test is
//! parameterized over the statuses of the delegates. Each hook is a mock that
//! must get exactly one call, of the method under test, as the StrictMock of the
//! C++ test requires. Every parameter set of the C++ test is listed here.

use std::cell::RefCell;
use std::rc::Rc;

use components_safe_browsing_s6::file_error::FileError;
use services_network_s9::copy_or_move_hook_delegate::{
    CopyOrMoveHookDelegate, ErrorAction, ErrorCallback, StatusCallback,
};
use storage_browser_s1::file_system_url::FileSystemURL;
use url_s2::gurl::GURL;

use super::{CopyOrMoveHookDelegateComposite, Parent};

type Calls = Rc<RefCell<Vec<&'static str>>>;

/// A delegate that records the methods it gets, and returns `status` to the
/// status callbacks. Its error callback is never run, as the default gmock action
/// of the C++ mock.
struct MockHook {
    status: FileError,
    calls: Calls,
}

impl CopyOrMoveHookDelegate for MockHook {
    fn is_composite(&self) -> bool {
        false
    }

    fn on_begin_process_file(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        callback: StatusCallback,
    ) {
        self.calls.borrow_mut().push("OnBeginProcessFile");
        callback(self.status);
    }

    fn on_begin_process_directory(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        callback: StatusCallback,
    ) {
        self.calls.borrow_mut().push("OnBeginProcessDirectory");
        callback(self.status);
    }

    fn on_progress(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        _size: i64,
    ) {
        self.calls.borrow_mut().push("OnProgress");
    }

    fn on_error(
        &self,
        _source_url: &FileSystemURL,
        _destination_url: &FileSystemURL,
        _error: FileError,
        _callback: ErrorCallback,
    ) {
        self.calls.borrow_mut().push("OnError");
    }

    fn on_end_copy(&self, _source_url: &FileSystemURL, _destination_url: &FileSystemURL) {
        self.calls.borrow_mut().push("OnEndCopy");
    }

    fn on_end_move(&self, _source_url: &FileSystemURL, _destination_url: &FileSystemURL) {
        self.calls.borrow_mut().push("OnEndMove");
    }

    fn on_end_remove_source(&self, _source_url: &FileSystemURL) {
        self.calls.borrow_mut().push("OnEndRemoveSource");
    }
}

/// `GetLeadingOK`: the number of leading statuses that are `FILE_OK`.
fn get_leading_ok(status: &[FileError]) -> usize {
    status
        .iter()
        .position(|s| *s != FileError::Ok)
        .unwrap_or(status.len())
}

fn source_url() -> FileSystemURL {
    FileSystemURL::create_for_test(&GURL::from_bytes(
        &url_parse_s1::Url::default(),
        b"filesystem:http://source",
    ))
}

fn destination_url() -> FileSystemURL {
    FileSystemURL::create_for_test(&GURL::from_bytes(
        &url_parse_s1::Url::default(),
        b"filesystem:http://destination",
    ))
}

/// `BuildComposite` with a method that is called with a status: each hook
/// returns the status at its index. Returns the composite and the calls of each
/// hook.
fn build(status: &[FileError]) -> (CopyOrMoveHookDelegateComposite, Vec<Calls>) {
    let mut root = CopyOrMoveHookDelegateComposite::new();
    let mut all_calls = Vec::new();
    for &status in status {
        let calls: Calls = Rc::new(RefCell::new(Vec::new()));
        all_calls.push(Rc::clone(&calls));
        let hook: Box<dyn CopyOrMoveHookDelegate> = Box::new(MockHook { status, calls });
        root = CopyOrMoveHookDelegateComposite::create_or_add(Parent::from(root), hook);
    }
    (root, all_calls)
}

/// The statuses of the C++ `INSTANTIATE_TEST_SUITE_P` (`base::File::Error`
/// values, mapped to `FileError`).
fn parameters() -> Vec<Vec<FileError>> {
    use FileError::{Abort as ABORT, Failed as FAILED, Ok as OK};
    vec![
        vec![OK],
        vec![OK, OK],
        vec![OK, OK, OK],
        vec![ABORT],
        vec![ABORT, OK],
        vec![ABORT, FAILED],
        vec![ABORT, OK, FAILED],
        vec![OK, ABORT],
        vec![OK, ABORT, OK],
        vec![OK, ABORT, FAILED],
        vec![OK, ABORT, OK, FAILED],
    ]
}

/// `TestContinuation`: a method whose status callback reports one status.
fn test_continuation(
    status: &[FileError],
    method: &'static str,
    call: impl Fn(&CopyOrMoveHookDelegateComposite, StatusCallback),
) {
    let (composite, all_calls) = build(status);
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    call(
        &composite,
        Box::new(move |s| {
            *sink.borrow_mut() = Some(s);
        }),
    );
    // All instances end up in the same list.
    assert_eq!(composite.delegate_count(), status.len());
    for calls in &all_calls {
        assert_eq!(*calls.borrow(), vec![method]);
    }
    // The first non OK value is returned, or OK.
    let leading = get_leading_ok(status);
    let expected = if leading >= status.len() {
        FileError::Ok
    } else {
        status[leading]
    };
    assert_eq!(*result.borrow(), Some(expected));
}

/// `TestSimpleMethod`: a method without a callback.
fn test_simple_method(
    status: &[FileError],
    method: &'static str,
    call: impl Fn(&CopyOrMoveHookDelegateComposite),
) {
    let (composite, all_calls) = build(status);
    call(&composite);
    // All instances end up in the same list.
    assert_eq!(composite.delegate_count(), status.len());
    for calls in &all_calls {
        assert_eq!(*calls.borrow(), vec![method]);
    }
}

#[test]
fn on_begin_process_file_p() {
    for status in parameters() {
        let source = source_url();
        let destination = destination_url();
        test_continuation(&status, "OnBeginProcessFile", |composite, callback| {
            composite.on_begin_process_file(&source, &destination, callback);
        });
    }
}

#[test]
fn on_begin_process_directory_p() {
    for status in parameters() {
        let source = source_url();
        let destination = destination_url();
        test_continuation(&status, "OnBeginProcessDirectory", |composite, callback| {
            composite.on_begin_process_directory(&source, &destination, callback);
        });
    }
}

#[test]
fn on_progress_p() {
    for status in parameters() {
        let source = source_url();
        let destination = destination_url();
        test_simple_method(&status, "OnProgress", |composite| {
            composite.on_progress(&source, &destination, 0);
        });
    }
}

#[test]
fn on_error_p() {
    for status in parameters() {
        let source = source_url();
        let destination = destination_url();
        test_simple_method(&status, "OnError", |composite| {
            composite.on_error(&source, &destination, FileError::Failed, Box::new(|_| {}));
        });
    }
}

#[test]
fn on_end_copy_p() {
    for status in parameters() {
        let source = source_url();
        let destination = destination_url();
        test_simple_method(&status, "OnEndCopy", |composite| {
            composite.on_end_copy(&source, &destination);
        });
    }
}

#[test]
fn on_end_move_p() {
    for status in parameters() {
        let source = source_url();
        let destination = destination_url();
        test_simple_method(&status, "OnEndMove", |composite| {
            composite.on_end_move(&source, &destination);
        });
    }
}

#[test]
fn on_end_remove_source_p() {
    for status in parameters() {
        let source = source_url();
        test_simple_method(&status, "OnEndRemoveSource", |composite| {
            composite.on_end_remove_source(&source);
        });
    }
}

/// Not in the C++ test: the error barrier returns the first action that is not
/// `Default`, in arrival order, and the composite of no delegate answers `Default`
/// at once.
#[test]
fn on_error_reduces_to_first_non_default_action() {
    struct ErrorHook(ErrorAction);
    impl CopyOrMoveHookDelegate for ErrorHook {
        fn is_composite(&self) -> bool {
            false
        }
        fn on_error(
            &self,
            _source_url: &FileSystemURL,
            _destination_url: &FileSystemURL,
            _error: FileError,
            callback: ErrorCallback,
        ) {
            callback(self.0);
        }
    }
    let actions = [
        ErrorAction::Default,
        ErrorAction::Skip,
        ErrorAction::Default,
    ];
    let mut root = CopyOrMoveHookDelegateComposite::new();
    for action in actions {
        let hook: Box<dyn CopyOrMoveHookDelegate> = Box::new(ErrorHook(action));
        root = CopyOrMoveHookDelegateComposite::create_or_add(Parent::from(root), hook);
    }
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    let source = source_url();
    let destination = destination_url();
    root.on_error(
        &source,
        &destination,
        FileError::Failed,
        Box::new(move |action| *sink.borrow_mut() = Some(action)),
    );
    assert_eq!(*result.borrow(), Some(ErrorAction::Skip));

    let empty = CopyOrMoveHookDelegateComposite::new();
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    empty.on_error(
        &source,
        &destination,
        FileError::Failed,
        Box::new(move |action| *sink.borrow_mut() = Some(action)),
    );
    assert_eq!(*result.borrow(), Some(ErrorAction::Default));
}

/// Not in the C++ test: an empty composite answers `FILE_OK` at once, as the
/// `BarrierCallback` with zero callbacks runs its callback immediately.
#[test]
fn empty_composite_answers_ok_at_once() {
    let empty = CopyOrMoveHookDelegateComposite::new();
    let result = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
    let source = source_url();
    let destination = destination_url();
    empty.on_begin_process_file(
        &source,
        &destination,
        Box::new(move |s| *sink.borrow_mut() = Some(s)),
    );
    assert_eq!(*result.borrow(), Some(FileError::Ok));
}
