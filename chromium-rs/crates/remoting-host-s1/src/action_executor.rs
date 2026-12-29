// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Executes keyboard and other actions requested by the client. Ports
//! `remoting/host/action_executor.{h,cc}`.

use chromium_proto::remoting::proto::action::ActionRequest;

/// `ActionExecutor`.
pub trait ActionExecutor {
    /// Implementations must never assume that any field of `request` is
    /// present, nor that its contents are valid.
    fn execute_action(&mut self, request: &ActionRequest);
}

impl dyn ActionExecutor {
    /// `ActionExecutor::Create()`: creates an executor for the current
    /// platform. The Linux build of the C++ returns null, so this does too.
    pub fn create() -> Option<Box<dyn ActionExecutor>> {
        None
    }
}
