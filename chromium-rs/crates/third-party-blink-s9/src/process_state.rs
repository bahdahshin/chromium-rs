// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `third_party/blink/renderer/platform/scheduler/common/process_state.h` and `.cc`.
//!
//! The C++ global is a `base::LazyInstance::Leaky`, one per process. It is a
//! `static` here: its only field is an atomic, which is const-constructible.

use std::sync::atomic::AtomicBool;

/// `blink::scheduler::internal::ProcessState`.
pub struct ProcessState {
    pub is_process_backgrounded: AtomicBool,
}

static PROCESS_STATE: ProcessState = ProcessState {
    is_process_backgrounded: AtomicBool::new(false),
};

impl ProcessState {
    /// `Get`: the one state of the process.
    pub fn get() -> &'static ProcessState {
        &PROCESS_STATE
    }
}
