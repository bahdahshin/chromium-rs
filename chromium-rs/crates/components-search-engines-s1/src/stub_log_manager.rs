// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `StubLogManager`, from `components/autofill/core/browser/logging/stub_log_manager.h`
//! and `.cc`.
//!
//! A no-op [`RoutingLogManager`] for tests. The manager is in
//! `components-autofill-s9`, and its submitter is
//! [`crate::log_buffer_submitter::LogBufferSubmitter`].

use chromium_base::value::Dict;
use components_autofill_s9::log_manager::{LogManager, RoutingLogManager};

use crate::log_buffer_submitter::LogBufferSubmitter;

/// `StubLogManager`: use in tests only, to get a no-op `LogManager`.
#[derive(Debug, Default)]
pub struct StubLogManager;

impl StubLogManager {
    /// `StubLogManager()`.
    pub fn new() -> Self {
        Self
    }
}

impl LogManager for StubLogManager {
    fn is_logging_active(&self) -> bool {
        true
    }

    fn log(&self) -> LogBufferSubmitter<'_> {
        LogBufferSubmitter::new(Some(self as &dyn LogManager))
    }

    fn process_log(&self, node: Dict) {
        let _ = node;
    }
}

impl RoutingLogManager for StubLogManager {
    fn on_log_router_availability_changed(&self, router_can_be_used: bool) {
        let _ = router_can_be_used;
    }

    fn set_suspended(&self, suspended: bool) {
        let _ = suspended;
    }
}
