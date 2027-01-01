// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/patch/public/cpp/patch.h` and `.cc`.
//!
//! The C++ takes `base::File` objects, which are converted to Mojo handles when
//! they are sent. This port takes the Mojo file types that the conversion gives:
//! `ReadOnlyFile` for the input and the patch, and `File` for the output.

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::components::services::patch::public::mojom::file_patcher::{
    FilePatcher, ZucchiniStatus,
};
use chromium_mojom::mojo::public::mojom::base::file::{File, ReadOnlyFile};
use components_zucchini_s2::zucchini::status::Code;
use std::cell::RefCell;
use std::rc::Rc;

/// Receives the status of a patch as an integer.
type IntCallback = Box<dyn FnOnce(i32)>;

/// `patch::PatchParams`: the remote of the patcher and the callback. The
/// remote is kept until the callback runs, and the callback runs once.
struct PatchParams {
    file_patcher: RefCell<Option<Remote<dyn FilePatcher>>>,
    callback: RefCell<Option<IntCallback>>,
}

impl PatchParams {
    /// `PatchParams::TakeCallback`: gives the callback, which is then run once.
    fn take_callback(&self) -> Option<IntCallback> {
        self.callback.borrow_mut().take()
    }
}

/// `PatchDone`: drops the remote, then runs the callback with `result`. A
/// callback that has already run is not run again.
fn patch_done(params: Rc<PatchParams>, result: i32) {
    // `reset()` of the remote. The disconnect handler holds a strong reference
    // to the params, so it is replaced too, which breaks that reference cycle.
    let remote = params.file_patcher.borrow_mut().take();
    if let Some(remote) = remote {
        remote.set_disconnect_handler(|| {});
    }
    if let Some(callback) = params.take_callback() {
        callback(result);
    }
}

/// `patch::PuffPatch`: applies a puff patch. The callback gets the result of the
/// patcher. If the patcher goes away first, the callback gets -1.
pub fn puff_patch(
    file_patcher: PendingRemote<dyn FilePatcher>,
    input_file: ReadOnlyFile,
    patch_file: ReadOnlyFile,
    output_file: File,
    callback: Box<dyn FnOnce(i32)>,
) {
    // Use a context object to share callback.
    let patch_params = Rc::new(PatchParams {
        file_patcher: RefCell::new(None),
        callback: RefCell::new(Some(callback)),
    });
    let remote = file_patcher.bind();
    let disconnect_params = Rc::clone(&patch_params);
    remote.set_disconnect_handler(move || patch_done(disconnect_params, -1));
    let reply_params = Rc::clone(&patch_params);
    remote.call(move |patcher| {
        patcher.patch_file_puff_patch(
            input_file,
            patch_file,
            output_file,
            Box::new(move |result| patch_done(reply_params, result)),
        );
    });
    // The remote is kept until the callback runs.
    *patch_params.file_patcher.borrow_mut() = Some(remote);
}

/// `ZucchiniStatus` as the `zucchini::status::Code` of the C++ callback.
fn zucchini_status_to_code(status: ZucchiniStatus) -> Code {
    match status {
        ZucchiniStatus::kStatusSuccess => Code::Success,
        ZucchiniStatus::kStatusInvalidParam => Code::InvalidParam,
        ZucchiniStatus::kStatusFileReadError => Code::FileReadError,
        ZucchiniStatus::kStatusFileWriteError => Code::FileWriteError,
        ZucchiniStatus::kStatusPatchReadError => Code::PatchReadError,
        ZucchiniStatus::kStatusPatchWriteError => Code::PatchWriteError,
        ZucchiniStatus::kStatusInvalidOldImage => Code::InvalidOldImage,
        ZucchiniStatus::kStatusInvalidNewImage => Code::InvalidNewImage,
        ZucchiniStatus::kStatusDiskFull => Code::DiskFull,
        ZucchiniStatus::kStatusIoError => Code::IoError,
        ZucchiniStatus::kStatusFatal => Code::Fatal,
    }
}

/// `patch::ZucchiniPatch`: applies a Zucchini patch. The remote is kept until
/// the reply arrives, and then the callback gets the status. If the reply never
/// arrives, the callback is dropped without running.
pub fn zucchini_patch(
    file_patcher: PendingRemote<dyn FilePatcher>,
    input_file: ReadOnlyFile,
    patch_file: ReadOnlyFile,
    output_file: File,
    callback: Box<dyn FnOnce(Code)>,
) {
    let patcher = Rc::new(file_patcher.bind());
    let keep_patcher = Rc::clone(&patcher);
    patcher.call(move |remote| {
        remote.patch_file_zucchini(
            input_file,
            patch_file,
            output_file,
            Box::new(move |status| {
                // The remote is released before the callback runs, as in C++.
                drop(keep_patcher);
                callback(zucchini_status_to_code(status));
            }),
        );
    });
}
