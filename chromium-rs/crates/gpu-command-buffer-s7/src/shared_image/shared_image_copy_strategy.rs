// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/shared_image/shared_image_copy_strategy.h` and
//! `.cc`.
//!
//! `SharedImageBacking` is not ported yet, so the strategy is generic over the
//! backing type `B`. The backings are passed by reference, where the C++ passes
//! pointers that are not null.

/// `gpu::SharedImageCopyStrategy`: copies the data of one backing to another.
pub trait SharedImageCopyStrategy<B: ?Sized> {
    /// Returns true if this strategy can be used to copy between the given
    /// source and destination backings.
    fn can_copy(&mut self, src_backing: &B, dst_backing: &B) -> bool;

    /// Performs a copy from the source to the destination backing. Returns true
    /// on success, false otherwise.
    fn copy(&mut self, src_backing: &B, dst_backing: &B) -> bool;

    /// Performs a potentially asynchronous copy from the source to the
    /// destination backing, calling `callback` with the result when it is
    /// done. The default makes a synchronous [`SharedImageCopyStrategy::copy`]
    /// and calls the callback at once.
    fn copy_async(&mut self, src_backing: &B, dst_backing: &B, callback: Box<dyn FnOnce(bool)>) {
        let result = self.copy(src_backing, dst_backing);
        callback(result);
    }
}
