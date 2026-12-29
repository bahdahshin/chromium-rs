// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/completion_repeating_callback.h`.

use std::rc::Rc;

/// `net::CompletionRepeatingCallback`: a repeating callback that takes one
/// `int`, such as a byte count or a network error. It is deprecated in C++, and
/// kept here for the callers that still use it.
pub type CompletionRepeatingCallback = Rc<dyn Fn(i32)>;
