// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Logs host status events to the operating system log. Ports
//! `remoting/host/host_event_logger.h`.
//!
//! `HostEventLogger::Create` is declared here and defined in a platform file
//! outside this slice, and it needs `HostStatusMonitor`, which is not ported.
//! It is not ported.

/// `HostEventLogger`. The header has no methods of its own.
pub trait HostEventLogger {}
