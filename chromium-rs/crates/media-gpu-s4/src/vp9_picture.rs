// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/vp9_picture.h` and `media/gpu/vp9_picture.cc`.
//!
//! The C++ class has subclasses for V4L2 and VA-API that are in other slices.
//! The base class is the whole type here, so `as_v4l2_vp9_picture` and
//! `as_vaapi_vp9_picture` are not ported: the base returns `nullptr` in C++,
//! and the Rust type has no subclass to return.

use std::rc::Rc;

use media_gpu_s1::codec_picture::CodecPicture;
use net_url_request_s2::video_encode_accelerator::Vp9Metadata;
use vp9_parser::FrameHeader;

/// A VP9 picture: the common codec picture fields, the frame header and the
/// metadata for encoding.
#[derive(Debug)]
pub struct Vp9Picture {
    /// The fields that every codec picture has, `CodecPicture`.
    pub codec: CodecPicture,
    /// The frame header of the picture. It is a fresh default header when the
    /// picture is created.
    pub frame_hdr: Box<FrameHeader>,
    /// Metadata for the encoder, if any.
    pub metadata_for_encoding: Option<Vp9Metadata>,
}

impl Default for Vp9Picture {
    /// `VP9Picture::VP9Picture()`: a default frame header and no encoding
    /// metadata.
    fn default() -> Self {
        Self {
            codec: CodecPicture::default(),
            frame_hdr: Box::default(),
            metadata_for_encoding: None,
        }
    }
}

impl Vp9Picture {
    /// Creates a copy of this picture, used to implement show_existing_frame.
    ///
    /// The copy has the common codec picture fields of this picture. Its
    /// `frame_hdr` is a fresh default header, and `metadata_for_encoding` is
    /// not copied, as in the C++.
    pub fn duplicate(&self) -> Rc<Vp9Picture> {
        let mut ret = Self::create_duplicate();
        ret.codec.copy_common_fields_from(&self.codec);
        // No members of VP9Picture to copy. `frame_hdr` will be replaced and
        // `metadata_for_encoding` is not used during decoding.
        Rc::new(ret)
    }

    /// `VP9Picture::CreateDuplicate()`. The C++ subclasses override this
    /// method; this crate has no subclass, so the copy is a plain picture.
    pub fn create_duplicate() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_picture_has_default_header_and_no_metadata() {
        let pic = Vp9Picture::default();
        assert_eq!(*pic.frame_hdr, FrameHeader::default());
        assert!(pic.metadata_for_encoding.is_none());
        assert_eq!(pic.codec.bitstream_id(), -1);
    }

    #[test]
    fn duplicate_copies_common_fields_only() {
        let mut pic = Vp9Picture::default();
        pic.codec.set_bitstream_id(7);
        pic.frame_hdr.refresh_frame_flags = 0x5a;
        pic.metadata_for_encoding = Some(Vp9Metadata {
            inter_pic_predicted: true,
            ..Vp9Metadata::default()
        });

        let copy = pic.duplicate();
        assert_eq!(copy.codec.bitstream_id(), 7);
        // The header is not copied: the copy has the default header.
        assert_eq!(copy.frame_hdr.refresh_frame_flags, 0);
        assert!(copy.metadata_for_encoding.is_none());
    }
}
