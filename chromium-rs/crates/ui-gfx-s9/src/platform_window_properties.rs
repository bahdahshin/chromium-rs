// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The properties of a `PlatformWindow`. The C++ window inherits
//! `ui::PropertyHandler`, and the `Set*` and `Get*` functions of the extension
//! and handler headers store their objects in it as properties.
//!
//! The C++ properties are raw pointers that do not own the object. Here each
//! one is an owned `Weak` pointer, which does not own the object either. A
//! `Get` gives `None` once the object is gone. Raw pointers would need unsafe
//! code.

use ui_base_s1::class_property::PropertyHandler;

/// The property handler of a platform window: the `PropertyHandler` that the C++
/// `PlatformWindow` inherits.
pub trait PlatformWindowProperties {
    /// The property handler, for reads.
    fn properties(&self) -> &PropertyHandler;

    /// The property handler, for writes.
    fn properties_mut(&mut self) -> &mut PropertyHandler;
}
