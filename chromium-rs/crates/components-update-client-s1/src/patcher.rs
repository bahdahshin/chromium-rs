// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/patcher.h`, an interface. The files are
//! `std::fs::File`, since `base::File` has no crate.

use std::fs::File;
use std::rc::Rc;

/// `Patcher::PatchCompleteCallback`: the result code.
pub type PatchCompleteCallback = Box<dyn FnOnce(i32)>;

/// `Patcher`. Each method calls `callback` with a result code: `puffin::P_OK`
/// (1) or another code on failure for Puffin, and
/// `zucchini::status::kStatusSuccess` (0) or a non-zero code for Zucchini.
pub trait Patcher {
    /// Applies the Puffin patch in `patch_file` to `input_file`, writing the
    /// result to `output_file`. `is_foreground` requests foreground priority.
    fn patch_puff_patch(
        &self,
        is_foreground: bool,
        input_file: File,
        patch_file: File,
        output_file: File,
        callback: PatchCompleteCallback,
    );

    /// Applies the Zucchini patch in `patch_file` to `input_file`, writing the
    /// result to `output_file`. May drop `callback` if the patcher process
    /// disconnects.
    fn patch_zucchini(
        &self,
        is_foreground: bool,
        input_file: File,
        patch_file: File,
        output_file: File,
        callback: PatchCompleteCallback,
    );
}

/// `PatcherFactory`.
pub trait PatcherFactory {
    fn create(&self) -> Rc<dyn Patcher>;
}
