// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The message `PositionProto` of `chrome/browser/ash/arc/input_overlay/db/proto/app_data.proto`.
//! `chromium-proto` does not have this file yet, so the message is written out
//! here with the one field it has. Its field is `repeated float anchor_to_target = 1`.

/// `arc::input_overlay::PositionProto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PositionProto {
    /// `anchor_to_target`: the x and y values. The C++ `RepeatedField` is a `Vec`.
    pub anchor_to_target: Vec<f32>,
}

impl PositionProto {
    /// `add_anchor_to_target`.
    pub fn add_anchor_to_target(&mut self, value: f32) {
        self.anchor_to_target.push(value);
    }
}
