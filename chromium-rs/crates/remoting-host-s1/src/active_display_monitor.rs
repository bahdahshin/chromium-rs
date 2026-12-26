// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reports the display that is active. Ports `remoting/host/active_display_monitor.{h,cc}`.

use std::rc::Rc;

use chromium_base::task::TaskQueue;

use crate::webrtc_types::ScreenId;

/// `ActiveDisplayMonitor::Callback`.
pub type Callback = Rc<dyn Fn(ScreenId)>;

/// `ActiveDisplayMonitor`. It has no methods of its own in the header.
pub trait ActiveDisplayMonitor {}

impl dyn ActiveDisplayMonitor {
    /// `ActiveDisplayMonitor::Create()`. The C++ is `NOTIMPLEMENTED()` and
    /// returns null, which this does too.
    pub fn create(
        _ui_task_runner: Rc<TaskQueue>,
        _active_display_callback: Callback,
    ) -> Option<Box<dyn ActiveDisplayMonitor>> {
        None
    }
}
