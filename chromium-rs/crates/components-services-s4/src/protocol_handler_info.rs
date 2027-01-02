// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/protocol_handler_info.{h,cc}`.

use chromium_base::value::{Dict, Value};
use url_s2::gurl::GURL;

/// `apps::ProtocolHandlerInfo`: a protocol that an app handles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProtocolHandlerInfo {
    pub protocol: String,
    pub url: GURL,
    pub name: String,
}

/// `apps::ProtocolHandlers`.
pub type ProtocolHandlers = Vec<ProtocolHandlerInfo>;

impl ProtocolHandlerInfo {
    /// `ProtocolHandlerInfo::AsDebugValue`. The `url` is the canonical spec,
    /// which is ASCII, so the conversion to text keeps every byte.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        root.insert("protocol".to_string(), Value::String(self.protocol.clone()));
        root.insert(
            "url".to_string(),
            Value::String(String::from_utf8_lossy(self.url.spec()).into_owned()),
        );
        if !self.name.is_empty() {
            root.insert("name".to_string(), Value::String(self.name.clone()));
        }
        Value::Dict(root)
    }
}
