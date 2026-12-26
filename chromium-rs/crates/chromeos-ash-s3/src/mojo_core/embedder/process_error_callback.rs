// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/embedder/process_error_callback.h`.

use std::rc::Rc;

/// `ProcessErrorCallback`: a `RepeatingCallback` that receives an error
/// message. The callback is run on the thread of the caller, so it is an `Rc`.
pub type ProcessErrorCallback = Rc<dyn Fn(&str)>;
