// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/codec_picture.h`: the state that every codec picture carries.
//!
//! C++ `CodecPicture` is a reference-counted base class. Here it is a plain
//! struct that a codec picture holds as a field, and the codec picture derefs
//! to it. Reference counting is done by the caller with `Rc`.

use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decrypt_config::DecryptConfig;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// The fields shared by all codec pictures.
#[derive(Debug)]
pub struct CodecPicture {
    bitstream_id: i32,
    visible_rect: Rect,
    decrypt_config: Option<Box<DecryptConfig>>,
    colorspace: VideoColorSpace,
    hdr_metadata: HdrMetadata,
}

impl Default for CodecPicture {
    /// `CodecPicture::CodecPicture()`: the bitstream id is -1 and the colour
    /// space is unspecified.
    fn default() -> Self {
        Self {
            bitstream_id: -1,
            visible_rect: Rect::default(),
            decrypt_config: None,
            colorspace: VideoColorSpace::default(),
            hdr_metadata: HdrMetadata::default(),
        }
    }
}

impl CodecPicture {
    pub fn bitstream_id(&self) -> i32 {
        self.bitstream_id
    }

    pub fn set_bitstream_id(&mut self, bitstream_id: i32) {
        self.bitstream_id = bitstream_id;
    }

    pub fn visible_rect(&self) -> Rect {
        self.visible_rect
    }

    pub fn set_visible_rect(&mut self, rect: Rect) {
        self.visible_rect = rect;
    }

    /// The decryption configuration of the input stream for this picture, or
    /// `None` if it is not encrypted.
    pub fn decrypt_config(&self) -> Option<&DecryptConfig> {
        self.decrypt_config.as_deref()
    }

    pub fn set_decrypt_config(&mut self, config: Option<Box<DecryptConfig>>) {
        self.decrypt_config = config;
    }

    /// The colour space, unspecified by default.
    pub fn get_colorspace(&self) -> &VideoColorSpace {
        &self.colorspace
    }

    pub fn set_colorspace(&mut self, colorspace: VideoColorSpace) {
        self.colorspace = colorspace;
    }

    /// The dynamic HDR metadata, merged on top of the static metadata later.
    pub fn dynamic_hdr_metadata(&self) -> &HdrMetadata {
        &self.hdr_metadata
    }

    /// `SetDynamicHdrMetadata(hdr_metadata_bitstream, decoder_buffer)`: the
    /// side data of `decoder_buffer` takes precedence over the bitstream's
    /// metadata.
    pub fn set_dynamic_hdr_metadata(
        &mut self,
        hdr_metadata_bitstream: &HdrMetadata,
        decoder_buffer: Option<&DecoderBuffer>,
    ) {
        self.hdr_metadata.reset();
        self.hdr_metadata
            .merge_metadata_from(hdr_metadata_bitstream);
        if let Some(side_data) = decoder_buffer.and_then(|buffer| buffer.side_data()) {
            self.hdr_metadata
                .merge_metadata_from(&side_data.hdr_metadata);
        }
    }

    /// `SetDynamicHdrMetadata(decoder_buffer)`: only the side data of
    /// `decoder_buffer` is used.
    pub fn set_dynamic_hdr_metadata_from_buffer(&mut self, decoder_buffer: Option<&DecoderBuffer>) {
        self.hdr_metadata.reset();
        if let Some(side_data) = decoder_buffer.and_then(|buffer| buffer.side_data()) {
            self.hdr_metadata
                .merge_metadata_from(&side_data.hdr_metadata);
        }
    }

    /// `CopyCommonFieldsFrom`: copies everything except the decryption
    /// configuration.
    pub fn copy_common_fields_from(&mut self, src: &CodecPicture) {
        self.bitstream_id = src.bitstream_id;
        self.visible_rect = src.visible_rect;
        self.colorspace = src.colorspace;
        self.hdr_metadata = src.hdr_metadata.clone();
    }
}
