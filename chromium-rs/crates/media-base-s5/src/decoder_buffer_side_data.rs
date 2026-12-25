// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder_buffer_side_data.h` and `.cc`.
//!
//! The side data of a `DecoderBuffer`: the VP9 spatial layers, the alpha data,
//! the HDR metadata, the secure handle, the discard padding and the next config.

use crate::video_decoder_config::VideoDecoderConfig;
use chromium_base::time::TimeDelta;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// `DecoderBufferSideData::ConfigVariant`: an audio or a video config.
#[derive(Clone, Debug)]
pub enum ConfigVariant {
    Audio(AudioDecoderConfig),
    Video(Box<VideoDecoderConfig>),
}

/// The C++ `operator==` of two `std::variant`s of configs. Each config is
/// compared with its `Matches`, as the C++ `operator==` of the configs does.
impl PartialEq for ConfigVariant {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (ConfigVariant::Audio(config), ConfigVariant::Audio(other_config)) => {
                config.matches(other_config)
            }
            (ConfigVariant::Video(config), ConfigVariant::Video(other_config)) => {
                config.matches(other_config)
            }
            _ => false,
        }
    }
}

/// `DecoderBufferSideData::DiscardPadding`: the durations to discard from the
/// start and from the end of a frame.
pub type DiscardPadding = (TimeDelta, TimeDelta);

/// The C++ `DecoderBufferSideData`. The C++ copy constructor and copy assignment
/// are deleted, and the move operations and `Clone()` remain. Here `Clone` is
/// derived, and the derived copy is the same as the C++ `Clone()`.
#[derive(Clone, Debug, Default)]
pub struct DecoderBufferSideData {
    /// VP9 specific information.
    pub spatial_layers: Vec<u32>,
    /// The alpha data. The C++ `base::HeapArray<uint8_t>`.
    pub alpha_data: Vec<u8>,

    /// Container-level HDR metadata.
    pub hdr_metadata: HdrMetadata,

    /// Secure buffer handle corresponding to the decrypted contents of the
    /// associated `DecoderBuffer`. A non-zero value indicates this was set.
    ///
    /// Required by some hardware content protection mechanisms to ensure the
    /// decrypted buffer never leaves secure memory. When set, this
    /// `DecoderBuffer` generally carries the partially (headers in the clear)
    /// encrypted payload.
    pub secure_handle: u64,

    /// Duration of (audio) samples from the beginning and end of this frame
    /// which should be discarded after decoding. A value of `INFINITE_DURATION`
    /// for the first value indicates the entire frame should be discarded; the
    /// second value must be `TimeDelta::default()` in this case.
    pub discard_padding: DiscardPadding,

    /// If set, it signals that the current end of stream buffer is for a config
    /// change. The upcoming config may be used by the decoder to make more
    /// optimal decisions around reallocation and flushing. Only set on EOS
    /// buffers.
    pub next_config: Option<ConfigVariant>,
}

impl DecoderBufferSideData {
    /// `DecoderBufferSideData::Matches`: true if all the fields of `other` match
    /// this struct.
    pub fn matches(&self, other: &DecoderBufferSideData) -> bool {
        self.spatial_layers == other.spatial_layers
            && self.alpha_data == other.alpha_data
            && self.hdr_metadata == other.hdr_metadata
            && self.secure_handle == other.secure_handle
            && self.discard_padding == other.discard_padding
            && self.next_config == other.next_config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_side_data_matches_itself() {
        let a = DecoderBufferSideData::default();
        let b = a.clone();
        assert!(a.matches(&b));
        assert_eq!(
            a.discard_padding,
            (TimeDelta::default(), TimeDelta::default())
        );
    }

    #[test]
    fn different_secure_handle_does_not_match() {
        let a = DecoderBufferSideData::default();
        let b = DecoderBufferSideData {
            secure_handle: 7,
            ..DecoderBufferSideData::default()
        };
        assert!(!a.matches(&b));
    }

    #[test]
    fn different_alpha_data_does_not_match() {
        let a = DecoderBufferSideData::default();
        let b = DecoderBufferSideData {
            alpha_data: vec![1, 2, 3],
            ..DecoderBufferSideData::default()
        };
        assert!(!a.matches(&b));
    }
}
