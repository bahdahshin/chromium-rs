// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/top_host_provider.h`.

/// Queries the top hosts of a user.
pub trait TopHostProvider {
    /// Returns the top hosts. The order of the hosts is not guaranteed. Hosts
    /// are bytes, as C++ strings are.
    fn get_top_hosts(&mut self) -> Vec<Vec<u8>>;
}
