// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/host_event_reporter.h`.
//!
//! `HostEventReporter::Create()` is implemented outside this slice, and takes
//! a `HostStatusMonitor` that is not in any crate's interface yet.

/// `remoting::HostEventReporter`: monitors the host status and forwards the
/// events. Implementations are created by the caller. The C++ class has no
/// methods; its lifetime is the only interface.
pub trait HostEventReporter {}
