// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/child/child_thread.h`.
//!
//! `ChildThread` is the interface of the child process's main thread. Its
//! implementation is in `content/child`, which is in no slice. `PreCacheFont`
//! and `ReleaseCachedFonts` are compiled only on Windows, so they are not here.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use services_service_manager_public_cpp_1::stand_ins::GenericPendingReceiver;

/// `content::ChildThread`.
pub trait ChildThread {
    fn record_action(&mut self, action: &str);

    fn record_computed_action(&mut self, action: &str);

    fn bind_host_receiver(&mut self, receiver: GenericPendingReceiver);

    /// The `SingleThreadTaskRunner` of the IO thread, which the `TaskQueue` of
    /// `chromium-base` stands for.
    fn get_io_task_runner(&self) -> Rc<TaskQueue>;

    fn set_field_trial_group(&mut self, trial_name: &str, group_name: &str);
}
