// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/public/mdns_listener_update_type.h.

/// `net::MdnsListenerUpdateType`: the kinds of update from a
/// HostResolver::MdnsListener.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MdnsListenerUpdateType {
    #[default]
    Added,
    Changed,
    Removed,
}
