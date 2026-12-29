// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/traced_process.h` and `.cc`.
//!
//! `TracedProcess` is a class of static functions that forward to the
//! process's `TracedProcessImpl`. The C++ checks `USE_BLINK` and, for
//! `EnableSystemTracingService`, `IS_POSIX` and not Android. This port is for
//! the Linux and ChromeOS side, where all of these hold, so the forwarding is
//! unconditional.

use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::tracing::public::mojom::system_tracing_service::SystemTracingService;
use chromium_mojom::services::tracing::public::mojom::traced_process::TracedProcess as TracedProcessInterface;
use services_network_s13::traced_process_impl::TracedProcessImpl;

/// `tracing::TracedProcess`.
pub struct TracedProcess;

impl TracedProcess {
    /// `TracedProcess::ResetTracedProcessReceiver`.
    pub fn reset_traced_process_receiver() {
        TracedProcessImpl::get_instance().reset_traced_process_receiver();
    }

    /// `TracedProcess::OnTracedProcessRequest`.
    pub fn on_traced_process_request(receiver: PendingReceiver<dyn TracedProcessInterface>) {
        TracedProcessImpl::get_instance().on_traced_process_request(receiver);
    }

    /// `TracedProcess::EnableSystemTracingService`.
    pub fn enable_system_tracing_service(remote: PendingRemote<dyn SystemTracingService>) {
        TracedProcessImpl::get_instance().enable_system_tracing_service(remote);
    }
}
