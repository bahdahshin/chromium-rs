// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The position debug strings of the protocol events.
//!
//! The C++ events call `ClientToServerMessageToValue(request, options)`, which
//! prints each unique position with `UniquePosition::ToDebugString()` after it
//! reads the position with `FromProto` and no decompressor. This module does
//! the same.

use chromium_proto::components::sync::protocol::unique_position::UniquePosition as ProtoUniquePosition;
use components_sync_s5::proto_value_conversions::UniquePositionDebugString;
use components_sync_s7::base::unique_position::UniquePosition;
use third_party_api::Decompressor;

/// A decompressor that never decompresses, as the C++ `NoDecompressor`.
struct NoDecompressor;

impl Decompressor for NoDecompressor {
    fn decompress(&self, _data: &[u8], _max_size: usize) -> Option<Vec<u8>> {
        None
    }
}

/// `UniquePosition::ToDebugString()` of the positions in a protocol message.
pub(crate) struct PositionDebugStrings;

impl UniquePositionDebugString for PositionDebugStrings {
    fn to_debug_string(&self, proto: &ProtoUniquePosition) -> String {
        UniquePosition::from_proto(&NoDecompressor, proto).to_debug_string()
    }
}
