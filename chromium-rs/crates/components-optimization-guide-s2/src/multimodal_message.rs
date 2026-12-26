// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the type declared in
//! `components/optimization_guide/core/model_execution/multimodal_message.h`.
//!
//! The message classes of that header are not ported. See the crate
//! documentation.

/// `MultimodalType`: the kind of data stored for a field of a multimodal
/// message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MultimodalType {
    /// No multimodal data.
    None = 0,
    /// An image.
    Image = 1,
    /// Audio data.
    Audio = 2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multimodal_type_values() {
        assert_eq!(0, MultimodalType::None as i32);
        assert_eq!(1, MultimodalType::Image as i32);
        assert_eq!(2, MultimodalType::Audio as i32);
    }
}
