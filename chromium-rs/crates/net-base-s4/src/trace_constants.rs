// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/trace_constants.h`.
//!
//! Tracing is left out of this port, so there are no trace events. The
//! category name is kept, since it is a constant.

/// The trace category for network events that are disabled by default.
pub const fn net_tracing_category() -> &'static str {
    // TRACE_DISABLED_BY_DEFAULT("net") expands to this string.
    "disabled-by-default-net"
}
