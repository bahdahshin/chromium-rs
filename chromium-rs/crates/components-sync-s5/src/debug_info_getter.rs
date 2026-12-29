// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/debug_info_getter.h`.

use chromium_proto::components::sync::protocol::client_debug_info::DebugInfo;

/// `DebugInfoGetter`: the interface that the event listener implements, to give
/// the debug info to the syncer.
pub trait DebugInfoGetter {
    /// Gets the client debug info. Clear the info afterwards, so that the data
    /// is not sent more than once.
    fn get_debug_info(&self) -> DebugInfo;

    /// Clears the debug info.
    fn clear_debug_info(&mut self);
}
