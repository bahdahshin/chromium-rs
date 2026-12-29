// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/task.h`, an interface.

/// `Task`: a unit of update work. Shared with `Rc`, so the methods take
/// `&self`.
pub trait Task {
    fn run(&self);

    /// A best effort attempt to release resources and stop soon. A running task
    /// may still complete.
    fn cancel(&self);

    /// The ids of the CRXs associated with this update task.
    fn ids(&self) -> Vec<String>;

    fn name(&self) -> String;

    /// True if this task has foreground scheduling priority.
    fn is_foreground(&self) -> bool;
}
