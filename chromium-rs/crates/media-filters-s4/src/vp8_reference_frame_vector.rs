// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/vp8_reference_frame_vector.h` and
//! `vp8_reference_frame_vector.cc`.
//!
//! `Vp8ReferenceFrameVector` keeps the three VP8 reference frames (last,
//! golden and altref) and updates them as libvpx does.
//!
//! The C++ `SEQUENCE_CHECKER` is not ported: the owner uses the vector on one
//! thread, as the C++ does.

use crate::vp8_picture::VP8Picture;
use std::rc::Rc;
use vp8_parser::{AltRefreshMode, GoldenRefreshMode};

/// `kNumVp8ReferenceBuffers` from `media/parsers/vp8_parser.h`. The header is
/// in the `vp8-parser` slice, which does not export this constant.
pub const NUM_VP8_REFERENCE_BUFFERS: usize = 3;

/// `Vp8RefType` from `media/parsers/vp8_parser.h`. The header is in the
/// `vp8-parser` slice, which does not export this enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Vp8RefType {
    Last = 0,
    Golden = 1,
    AltRef = 2,
}

/// `media::Vp8ReferenceFrameVector`.
#[derive(Debug, Default)]
pub struct Vp8ReferenceFrameVector {
    reference_frames: [Option<Rc<VP8Picture>>; NUM_VP8_REFERENCE_BUFFERS],
}

impl Vp8ReferenceFrameVector {
    /// `Vp8ReferenceFrameVector()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Refresh()`. Updates the reference frames for a decoded picture, based
    /// on `update_reference_frames()` in libvpx: `vp8/encoder/onyx_if.c`.
    ///
    /// # Panics
    ///
    /// Panics if `pic` is not a frame that the decoder can use, as the C++
    /// `DCHECK`s do in debug builds. The `DCHECK`s are `debug_assert!`s here.
    pub fn refresh(&mut self, pic: Rc<VP8Picture>) {
        let frame_hdr = &pic.frame_hdr;
        if frame_hdr.is_keyframe() {
            self.reference_frames[Vp8RefType::Last as usize] = Some(Rc::clone(&pic));
            self.reference_frames[Vp8RefType::Golden as usize] = Some(Rc::clone(&pic));
            self.reference_frames[Vp8RefType::AltRef as usize] = Some(pic);
            return;
        }

        if frame_hdr.refresh_alternate_frame {
            self.reference_frames[Vp8RefType::AltRef as usize] = Some(Rc::clone(&pic));
        } else {
            match frame_hdr.copy_buffer_to_alternate {
                AltRefreshMode::CopyLastToAlt => {
                    debug_assert!(self.get_slot(Vp8RefType::Last).is_some());
                    self.reference_frames[Vp8RefType::AltRef as usize] =
                        self.reference_frames[Vp8RefType::Last as usize].clone();
                }
                AltRefreshMode::CopyGoldenToAlt => {
                    debug_assert!(self.get_slot(Vp8RefType::Golden).is_some());
                    self.reference_frames[Vp8RefType::AltRef as usize] =
                        self.reference_frames[Vp8RefType::Golden as usize].clone();
                }
                AltRefreshMode::NoAltRefresh => {
                    debug_assert!(self.get_slot(Vp8RefType::AltRef).is_some());
                }
                // The C++ switch has no case for the reserved value.
                AltRefreshMode::Reserved => {}
            }
        }

        if frame_hdr.refresh_golden_frame {
            self.reference_frames[Vp8RefType::Golden as usize] = Some(Rc::clone(&pic));
        } else {
            match frame_hdr.copy_buffer_to_golden {
                GoldenRefreshMode::CopyLastToGolden => {
                    debug_assert!(self.get_slot(Vp8RefType::Last).is_some());
                    self.reference_frames[Vp8RefType::Golden as usize] =
                        self.reference_frames[Vp8RefType::Last as usize].clone();
                }
                GoldenRefreshMode::CopyAltToGolden => {
                    debug_assert!(self.get_slot(Vp8RefType::AltRef).is_some());
                    self.reference_frames[Vp8RefType::Golden as usize] =
                        self.reference_frames[Vp8RefType::AltRef as usize].clone();
                }
                GoldenRefreshMode::NoGoldenRefresh => {
                    debug_assert!(self.get_slot(Vp8RefType::Golden).is_some());
                }
                // The C++ switch has no case for the reserved value.
                GoldenRefreshMode::Reserved => {}
            }
        }

        if frame_hdr.refresh_last {
            self.reference_frames[Vp8RefType::Last as usize] = Some(pic);
        } else {
            debug_assert!(self.get_slot(Vp8RefType::Last).is_some());
        }
    }

    /// `Clear()`. Drops every reference frame.
    pub fn clear(&mut self) {
        for frame in &mut self.reference_frames {
            *frame = None;
        }
    }

    /// `GetFrame()`. Returns the reference frame of `ref_type`, which may be
    /// empty.
    pub fn get_frame(&self, ref_type: Vp8RefType) -> Option<Rc<VP8Picture>> {
        self.get_slot(ref_type).cloned()
    }

    fn get_slot(&self, ref_type: Vp8RefType) -> Option<&Rc<VP8Picture>> {
        self.reference_frames
            .get(ref_type as usize)
            .and_then(Option::as_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vp8_parser::FrameType;

    /// A picture whose header has the given flags. Every flag starts at its
    /// C++ default.
    fn picture(
        keyframe: bool,
        refresh_golden: bool,
        refresh_alt: bool,
        copy_to_golden: GoldenRefreshMode,
        copy_to_alt: AltRefreshMode,
        refresh_last: bool,
    ) -> Rc<VP8Picture> {
        let mut pic = VP8Picture::new();
        pic.frame_hdr.frame_type = if keyframe {
            FrameType::Keyframe
        } else {
            FrameType::Interframe
        };
        pic.frame_hdr.refresh_golden_frame = refresh_golden;
        pic.frame_hdr.refresh_alternate_frame = refresh_alt;
        pic.frame_hdr.copy_buffer_to_golden = copy_to_golden;
        pic.frame_hdr.copy_buffer_to_alternate = copy_to_alt;
        pic.frame_hdr.refresh_last = refresh_last;
        Rc::new(pic)
    }

    fn same(a: &Option<Rc<VP8Picture>>, b: &Rc<VP8Picture>) -> bool {
        a.as_ref().is_some_and(|x| Rc::ptr_eq(x, b))
    }

    #[test]
    fn keyframe_replaces_all_references() {
        let mut refs = Vp8ReferenceFrameVector::new();
        let key = picture(
            true,
            false,
            false,
            GoldenRefreshMode::NoGoldenRefresh,
            AltRefreshMode::NoAltRefresh,
            false,
        );
        refs.refresh(Rc::clone(&key));
        assert!(same(&refs.get_frame(Vp8RefType::Last), &key));
        assert!(same(&refs.get_frame(Vp8RefType::Golden), &key));
        assert!(same(&refs.get_frame(Vp8RefType::AltRef), &key));
    }

    #[test]
    fn refresh_all_three_with_an_interframe() {
        let mut refs = Vp8ReferenceFrameVector::new();
        let key = picture(
            true,
            false,
            false,
            GoldenRefreshMode::NoGoldenRefresh,
            AltRefreshMode::NoAltRefresh,
            false,
        );
        refs.refresh(Rc::clone(&key));

        let inter = picture(
            false,
            true,
            true,
            GoldenRefreshMode::NoGoldenRefresh,
            AltRefreshMode::NoAltRefresh,
            true,
        );
        refs.refresh(Rc::clone(&inter));
        assert!(same(&refs.get_frame(Vp8RefType::Last), &inter));
        assert!(same(&refs.get_frame(Vp8RefType::Golden), &inter));
        assert!(same(&refs.get_frame(Vp8RefType::AltRef), &inter));
    }

    #[test]
    fn copy_last_to_golden_and_alt_before_refresh() {
        let mut refs = Vp8ReferenceFrameVector::new();
        let key = picture(
            true,
            false,
            false,
            GoldenRefreshMode::NoGoldenRefresh,
            AltRefreshMode::NoAltRefresh,
            false,
        );
        refs.refresh(Rc::clone(&key));

        // The new frame becomes the last frame. Golden and altref copy the
        // previous last frame, which is the keyframe.
        let inter = picture(
            false,
            false,
            false,
            GoldenRefreshMode::CopyLastToGolden,
            AltRefreshMode::CopyLastToAlt,
            true,
        );
        refs.refresh(Rc::clone(&inter));
        assert!(same(&refs.get_frame(Vp8RefType::Last), &inter));
        assert!(same(&refs.get_frame(Vp8RefType::Golden), &key));
        assert!(same(&refs.get_frame(Vp8RefType::AltRef), &key));
    }

    #[test]
    fn copy_between_golden_and_altref() {
        let mut refs = Vp8ReferenceFrameVector::new();
        let key = picture(
            true,
            false,
            false,
            GoldenRefreshMode::NoGoldenRefresh,
            AltRefreshMode::NoAltRefresh,
            false,
        );
        refs.refresh(Rc::clone(&key));

        // Golden is refreshed with the new frame. Altref copies golden.
        let second = picture(
            false,
            true,
            false,
            GoldenRefreshMode::NoGoldenRefresh,
            AltRefreshMode::CopyGoldenToAlt,
            true,
        );
        refs.refresh(Rc::clone(&second));
        assert!(same(&refs.get_frame(Vp8RefType::Golden), &second));
        assert!(same(&refs.get_frame(Vp8RefType::AltRef), &key));

        // Golden copies altref, which is the keyframe now.
        let third = picture(
            false,
            false,
            false,
            GoldenRefreshMode::CopyAltToGolden,
            AltRefreshMode::NoAltRefresh,
            true,
        );
        refs.refresh(Rc::clone(&third));
        assert!(same(&refs.get_frame(Vp8RefType::Golden), &key));
        assert!(same(&refs.get_frame(Vp8RefType::AltRef), &key));
        assert!(same(&refs.get_frame(Vp8RefType::Last), &third));
    }

    #[test]
    fn clear_drops_all_references() {
        let mut refs = Vp8ReferenceFrameVector::new();
        let key = picture(
            true,
            false,
            false,
            GoldenRefreshMode::NoGoldenRefresh,
            AltRefreshMode::NoAltRefresh,
            false,
        );
        refs.refresh(key);
        refs.clear();
        assert!(refs.get_frame(Vp8RefType::Last).is_none());
        assert!(refs.get_frame(Vp8RefType::Golden).is_none());
        assert!(refs.get_frame(Vp8RefType::AltRef).is_none());
    }
}
