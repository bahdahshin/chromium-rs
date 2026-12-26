// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/native_drawing_context.h`.
//!
//! On Linux and ChromeOS, `NativeDrawingContext` is `void*`. The Windows
//! (`HDC`) and Apple (`CGContextRef`) types are not ported.

use std::ffi::c_void;

/// The drawing context of the platform. It is an opaque pointer that the
/// caller owns.
pub type NativeDrawingContext = *mut c_void;
