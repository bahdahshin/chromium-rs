// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/session_usage.h`.

/// What a session is used for: a connection to the destination, or to a
/// proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SessionUsage {
    Destination,
    Proxy,
}
