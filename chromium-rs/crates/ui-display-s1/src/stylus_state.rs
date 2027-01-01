// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/devices/stylus_state.h`, which no crate has. It is a short
//! enum, so it is ported here for `input_controller`.

/// `ui::StylusState`: whether a stylus is in its garage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StylusState {
    Removed,
    Inserted,
}
