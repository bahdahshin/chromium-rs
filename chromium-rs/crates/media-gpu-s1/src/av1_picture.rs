// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/av1_picture.h`: an AV1 picture, with the frame header that the
//! decoder parsed for it.
//!
//! The frame header is libgav1's `ObuFrameHeader`, which no crate ports. The
//! picture takes it as the type parameter `H`, so the AV1 decoder can supply
//! the libgav1 type. `H` defaults to `()`.

use std::cell::RefCell;
use std::ops::Deref;
use std::ops::DerefMut;
use std::rc::Rc;

use crate::codec_picture::CodecPicture;
use net_url_request_s2::video_encode_accelerator::SvcGenericMetadata;

/// A shared AV1 picture, the Rust form of `scoped_refptr<AV1Picture>`.
pub type AV1PictureRef<H = ()> = Rc<RefCell<AV1Picture<H>>>;

/// `AV1Picture`. Derefs to the `CodecPicture` it extends.
#[derive(Debug)]
pub struct AV1Picture<H = ()> {
    base: CodecPicture,
    /// The frame header, as libgav1 parsed it.
    pub frame_header: H,
    /// The SVC layer information, when the encoder sets it.
    pub svc_generic: Option<SvcGenericMetadata>,
}

impl<H: Default> Default for AV1Picture<H> {
    fn default() -> Self {
        Self {
            base: CodecPicture::default(),
            frame_header: H::default(),
            svc_generic: None,
        }
    }
}

impl<H> Deref for AV1Picture<H> {
    type Target = CodecPicture;

    fn deref(&self) -> &CodecPicture {
        &self.base
    }
}

impl<H> DerefMut for AV1Picture<H> {
    fn deref_mut(&mut self) -> &mut CodecPicture {
        &mut self.base
    }
}

impl<H: Clone + Default> AV1Picture<H> {
    /// `AV1Picture::CreateDuplicate`: the base class makes a plain picture. A
    /// subclass in another crate passes its own constructor to
    /// [`AV1Picture::duplicate_with`].
    pub fn create_duplicate() -> Option<AV1PictureRef<H>> {
        Some(Rc::new(RefCell::new(Self::default())))
    }

    /// `AV1Picture::Duplicate`: a copy of the picture for the AV1
    /// `show_existing_frame` feature, or `None` if no picture can be made.
    /// The SVC metadata is not copied, as in C++.
    pub fn duplicate(&self) -> Option<AV1PictureRef<H>> {
        self.duplicate_with(Self::create_duplicate)
    }

    /// [`AV1Picture::duplicate`] with the constructor of the duplicate given
    /// by the caller, which is how a subclass overrides `CreateDuplicate`.
    pub fn duplicate_with(
        &self,
        create: impl FnOnce() -> Option<AV1PictureRef<H>>,
    ) -> Option<AV1PictureRef<H>> {
        let dup_pic = create()?;
        {
            let mut dup = dup_pic.borrow_mut();
            dup.base.copy_common_fields_from(&self.base);
            dup.frame_header = self.frame_header.clone();
        }
        Some(dup_pic)
    }
}
