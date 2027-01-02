// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/update_client/patch/patch_impl.h` and `.cc`: the patcher that
//! runs the Puffin and Zucchini patches in a patch service.
//!
//! The C++ `base::File` may be invalid. Here a file is a `std::fs::File`, and
//! an invalid one is `None`: the methods that take `Option<File>` check them,
//! and the [`Patcher`] trait, which takes valid files, calls them with `Some`.
//! The C++ `patch::PuffPatch` and `patch::ZucchiniPatch` are the calls of
//! [`PatchService`].

use std::fs::File;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::components::services::patch::public::mojom::file_patcher::FilePatcher;
use components_update_client_s1::patcher::{PatchCompleteCallback, Patcher, PatcherFactory};
use components_update_client_s1::update_client_errors::UnpackerError;
use components_zucchini_s2::zucchini::status::Code;

#[cfg(test)]
mod tests;

/// The calls of `patch::PuffPatch` and `patch::ZucchiniPatch`
/// (`components/services/patch/public/cpp/patch.h`) that this file makes. An
/// implementation converts the files to the mojo file handles, and calls the
/// remote patcher. Each call gives its result to the callback once.
pub trait PatchService {
    /// `patch::PuffPatch(file_patcher, old, patch, destination, callback)`.
    fn puff_patch(
        &self,
        file_patcher: PendingRemote<dyn FilePatcher>,
        old_file: File,
        patch_file: File,
        destination_file: File,
        callback: Box<dyn FnOnce(i32)>,
    );

    /// `patch::ZucchiniPatch(file_patcher, old, patch, destination, callback)`.
    fn zucchini_patch(
        &self,
        file_patcher: PendingRemote<dyn FilePatcher>,
        old_file: File,
        patch_file: File,
        destination_file: File,
        callback: Box<dyn FnOnce(Code)>,
    );
}

/// `PatchChromiumFactory::Callback`: gives the remote of a new patcher process.
pub type Callback = Rc<dyn Fn() -> PendingRemote<dyn FilePatcher>>;

/// `CheckFiles`: the error for the first file that is not valid, or 0 if all
/// the files are valid.
fn check_files(old_valid: bool, patch_valid: bool, destination_valid: bool) -> i32 {
    if !old_valid {
        return UnpackerError::PatchInvalidOldFile as i32;
    }
    if !patch_valid {
        return UnpackerError::PatchInvalidPatchFile as i32;
    }
    if !destination_valid {
        return UnpackerError::PatchInvalidNewFile as i32;
    }
    0
}

/// `PatcherImpl`: the patcher of this file.
struct PatcherImpl {
    callback: Callback,
    service: Rc<dyn PatchService>,
    queue: Rc<TaskQueue>,
}

impl PatcherImpl {
    /// `PatchPuffPatch` with files that may be invalid. An invalid file gives
    /// its error through `callback`, which runs as a posted task.
    fn patch_puff_patch_files(
        &self,
        old_file: Option<File>,
        patch_file: Option<File>,
        destination_file: Option<File>,
        callback: PatchCompleteCallback,
    ) {
        let error = check_files(
            old_file.is_some(),
            patch_file.is_some(),
            destination_file.is_some(),
        );
        if error != 0 {
            self.queue.post(move || callback(error));
            return;
        }
        let (Some(old_file), Some(patch_file), Some(destination_file)) =
            (old_file, patch_file, destination_file)
        else {
            return;
        };
        self.service.puff_patch(
            (self.callback)(),
            old_file,
            patch_file,
            destination_file,
            callback,
        );
    }

    /// `PatchZucchini` with files that may be invalid.
    fn patch_zucchini_files(
        &self,
        old_file: Option<File>,
        patch_file: Option<File>,
        destination_file: Option<File>,
        callback: PatchCompleteCallback,
    ) {
        let error = check_files(
            old_file.is_some(),
            patch_file.is_some(),
            destination_file.is_some(),
        );
        if error != 0 {
            self.queue.post(move || callback(error));
            return;
        }
        let (Some(old_file), Some(patch_file), Some(destination_file)) =
            (old_file, patch_file, destination_file)
        else {
            return;
        };
        // The C++ callback converts the status with `std::to_underlying`.
        self.service.zucchini_patch(
            (self.callback)(),
            old_file,
            patch_file,
            destination_file,
            Box::new(move |result: Code| callback(result as i32)),
        );
    }
}

impl Patcher for PatcherImpl {
    fn patch_puff_patch(
        &self,
        _is_foreground: bool,
        input_file: File,
        patch_file: File,
        output_file: File,
        callback: PatchCompleteCallback,
    ) {
        self.patch_puff_patch_files(
            Some(input_file),
            Some(patch_file),
            Some(output_file),
            callback,
        );
    }

    fn patch_zucchini(
        &self,
        _is_foreground: bool,
        input_file: File,
        patch_file: File,
        output_file: File,
        callback: PatchCompleteCallback,
    ) {
        self.patch_zucchini_files(
            Some(input_file),
            Some(patch_file),
            Some(output_file),
            callback,
        );
    }
}

/// `PatchChromiumFactory`: creates the patchers that run in the patch service.
pub struct PatchChromiumFactory {
    callback: Callback,
    service: Rc<dyn PatchService>,
    queue: Rc<TaskQueue>,
}

impl PatchChromiumFactory {
    /// `PatchChromiumFactory(callback)`. The error results of the patchers are
    /// posted to `queue`, where the C++ posts them to the current sequence.
    pub fn new(callback: Callback, service: Rc<dyn PatchService>, queue: Rc<TaskQueue>) -> Self {
        Self {
            callback,
            service,
            queue,
        }
    }
}

impl PatcherFactory for PatchChromiumFactory {
    /// `PatchChromiumFactory::Create()`.
    fn create(&self) -> Rc<dyn Patcher> {
        Rc::new(PatcherImpl {
            callback: Rc::clone(&self.callback),
            service: Rc::clone(&self.service),
            queue: Rc::clone(&self.queue),
        })
    }
}
