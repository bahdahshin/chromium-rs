// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Model types for client-side detection.
//!
//! Port of `components/safe_browsing/core/browser/client_side_detection/csd_model_type.h`.

/// The type of a client-side detection model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CsdModelType {
    None = 0,
    Flatbuffer = 1,
}
