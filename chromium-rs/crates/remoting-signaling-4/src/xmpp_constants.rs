// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants for the IQ stanzas used by the signaling protocol (XMPP).

/// A qualified XML name, as `jingle_xmpp::StaticQName` in the C++ code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaticQName {
    /// Namespace URI. Empty for names without a namespace.
    pub namespace: &'static str,
    /// Local part of the name.
    pub local_name: &'static str,
}

/// Value of the `type` attribute of a `set` IQ.
pub const IQ_TYPE_SET: &str = "set";
/// Value of the `type` attribute of a `result` IQ.
pub const IQ_TYPE_RESULT: &str = "result";
/// Value of the `type` attribute of an `error` IQ.
pub const IQ_TYPE_ERROR: &str = "error";

pub const QNAME_IQ: StaticQName = StaticQName {
    namespace: "jabber:client",
    local_name: "iq",
};
pub const QNAME_ID: StaticQName = StaticQName {
    namespace: "",
    local_name: "id",
};
pub const QNAME_TYPE: StaticQName = StaticQName {
    namespace: "",
    local_name: "type",
};
pub const QNAME_TO: StaticQName = StaticQName {
    namespace: "",
    local_name: "to",
};
pub const QNAME_FROM: StaticQName = StaticQName {
    namespace: "",
    local_name: "from",
};

/// Largest stanza, in bytes, that the signaling code accepts (64 KiB).
pub const MAX_STANZA_SIZE: usize = 64 * 1024;
