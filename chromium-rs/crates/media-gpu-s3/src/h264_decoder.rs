// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/h264_decoder.{h,cc}`: the H.264 decoder that gives the frames to
//! a hardware accelerator.
//!
//! The decoder keeps the H.264 parameter sets and the decoded picture buffer.
//! It does not run the decode itself. The accelerator does that through the
//! [`H264Accelerator`] trait.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use h264_parser::level_limits::level_to_max_dpb_mbs;
use h264_parser::types::{
    nal_unit_type, profile_idc, ChromaSampling, H264Error, H264Nalu, H264Pps, H264Profile,
    H264SeiMessage, H264SliceHeader, H264Sps,
};
use h264_parser::H264Parser;
use media_base_s1::limits;
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::{
    get_matrix_id, get_primary_id, get_transfer_id, MatrixID, VideoColorSpace,
};
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decrypt_config::DecryptConfig;
use media_gpu_s1::accelerated_video_decoder::{AcceleratedVideoDecoder, DecodeResult};
use media_gpu_s1::h264_dpb::{
    H264Picture, H264PictureField, H264PictureRef, H264PictureVector, H264DPB, REF_LIST_SIZE,
};
use media_parsers_s1::h26x_parser::{H26xSEIContentLightLevelInfo, H26xSEIMasteringDisplayInfo};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// A reference picture list entry. C++ leaves entries null when the list is
/// longer than the references that exist, so each entry can be empty.
pub type RefPicList = Vec<Option<H264PictureRef>>;

/// Status of an [`H264Accelerator`] call. C++ `H264Decoder::H264Accelerator::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum H264AcceleratorStatus {
    /// Operation completed successfully.
    Ok,
    /// Operation failed.
    Fail,
    /// Operation failed because some external data is missing. Retry the same
    /// operation later, once the data has been provided.
    TryAgain,
    /// Operation is not supported. Used by `set_stream` to indicate that the
    /// accelerator can not handle this operation.
    NotSupported,
}

/// `H264Decoder::H264Accelerator`: the hardware side of the decoder.
///
/// The default methods are the C++ default implementations.
pub trait H264Accelerator {
    /// Creates a new picture for decoding and reference. Returns `None` when
    /// the accelerator has no picture to give at the moment.
    fn create_h264_picture(&mut self) -> Option<H264PictureRef>;

    /// Creates a picture for secure decoding on ARM. Default: `None`.
    fn create_h264_picture_secure(&mut self, secure_handle: u64) -> Option<H264PictureRef> {
        let _ = secure_handle;
        None
    }

    /// Provides the raw NALU data for an SPS. Default: does nothing.
    fn process_sps(&mut self, sps: &H264Sps, sps_nalu_data: &[u8]) {
        let _ = (sps, sps_nalu_data);
    }

    /// Provides the raw NALU data for a PPS. Default: does nothing.
    fn process_pps(&mut self, pps: &H264Pps, pps_nalu_data: &[u8]) {
        let _ = (pps, pps_nalu_data);
    }

    /// Parses an encrypted slice header (CENCv1). Default: not supported.
    fn parse_encrypted_slice_header(
        &mut self,
        data: &[&[u8]],
        subsamples: &[SubsampleEntry],
        secure_handle: u64,
        slice_header_out: &mut H264SliceHeader,
    ) -> H264AcceleratorStatus {
        let _ = (data, subsamples, secure_handle, slice_header_out);
        H264AcceleratorStatus::NotSupported
    }

    /// Submits the metadata of the current frame. See C++ `SubmitFrameMetadata`.
    #[allow(clippy::too_many_arguments)]
    fn submit_frame_metadata(
        &mut self,
        sps: &H264Sps,
        pps: &H264Pps,
        dpb: &H264DPB,
        ref_pic_list_p0: &[Option<H264PictureRef>],
        ref_pic_list_b0: &[Option<H264PictureRef>],
        ref_pic_list_b1: &[Option<H264PictureRef>],
        pic: H264PictureRef,
    ) -> H264AcceleratorStatus;

    /// Submits one slice of the current frame. `data` is the whole NAL unit,
    /// including its header, as the C++ `nalu_data` and `nalu_size`.
    #[allow(clippy::too_many_arguments)]
    fn submit_slice(
        &mut self,
        pps: &H264Pps,
        slice_hdr: &H264SliceHeader,
        ref_pic_list0: &[Option<H264PictureRef>],
        ref_pic_list1: &[Option<H264PictureRef>],
        pic: H264PictureRef,
        data: &[u8],
        subsamples: &[SubsampleEntry],
    ) -> H264AcceleratorStatus;

    /// Decodes `pic` with the metadata and slices submitted since the last call.
    fn submit_decode(&mut self, pic: H264PictureRef) -> H264AcceleratorStatus;

    /// Schedules the output of `pic`. Returns false on failure.
    fn output_picture(&mut self, pic: H264PictureRef) -> bool;

    /// Drops the state cached in the accelerator that is not committed yet.
    fn reset(&mut self);

    /// Notifies the accelerator of a new stream. Default: not supported.
    fn set_stream(
        &mut self,
        stream: &[u8],
        decrypt_config: Option<&DecryptConfig>,
    ) -> H264AcceleratorStatus {
        let _ = (stream, decrypt_config);
        H264AcceleratorStatus::NotSupported
    }

    /// Whether the platform needs reference lists. Default: false.
    fn requires_ref_lists(&self) -> bool {
        false
    }
}

/// The decoder states. C++ `H264Decoder::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// After initialization, need an SPS.
    NeedStreamMetadata,
    /// Ready to decode from any point.
    Decoding,
    /// After `reset`, need a resume point.
    AfterReset,
    /// The following keep track of what step is next in `decode` processing,
    /// so that the step can be retried after `TryAgain`.
    ParseSliceHeader,
    TryPreprocessCurrentSlice,
    EnsurePicture,
    TryNewFrame,
    TryCurrentSlice,
    /// Error in decode, can't continue.
    Error,
}

/// The position of the NAL unit being processed in the stream buffer. The C++
/// keeps a pointer into the stream. Here it is a range of the buffer, which the
/// decoder re-reads on each call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CurrNalu {
    /// Start of the NAL unit data (its header included) in the stream.
    start: usize,
    /// End of the NAL unit data in the stream.
    end: usize,
    nal_ref_idc: u8,
    nal_unit_type: u8,
}

/// `H264Parser`'s parameter sets, kept by the decoder between calls.
///
/// `H264Parser` borrows the stream it parses, so the decoder cannot keep one.
/// Instead the decoder keeps each SPS and PPS with the bytes that parse it.
/// Every call makes a parser and feeds these bytes to it again, which gives
/// the same tables as the C++ parser.
#[derive(Debug, Default)]
struct ParamSets {
    /// Each SPS, and the start-code-prefixed NAL unit that parses it.
    sps: BTreeMap<i32, (H264Sps, Vec<u8>)>,
    /// Each PPS, and the start-code-prefixed NAL unit that parses it.
    pps: BTreeMap<i32, (H264Pps, Vec<u8>)>,
}

impl ParamSets {
    /// Stores an SPS as `H264Parser::ParseSPS` does: a PPS that refers to an SPS
    /// that changes is removed.
    fn insert_sps(&mut self, sps_id: i32, sps: H264Sps, nalu: Vec<u8>) {
        if self.sps.get(&sps_id).map(|(old, _)| old) != Some(&sps) {
            self.pps
                .retain(|_, (pps, _)| pps.seq_parameter_set_id != sps_id);
        }
        self.sps.insert(sps_id, (sps, nalu));
    }

    fn insert_pps(&mut self, pps_id: i32, pps: H264Pps, nalu: Vec<u8>) {
        self.pps.insert(pps_id, (pps, nalu));
    }

    /// The bytes that parse each stored set: SPSs first, then PPSs.
    fn replay_bytes(&self) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        (
            self.sps.values().map(|(_, nalu)| nalu.clone()).collect(),
            self.pps.values().map(|(_, nalu)| nalu.clone()).collect(),
        )
    }
}

/// Makes `parser` hold the parameter sets whose bytes are given. The bytes were
/// parsed without error when they were stored, so the results are not checked.
fn replay_param_sets<'a>(parser: &mut H264Parser<'a>, sps: &'a [Vec<u8>], pps: &'a [Vec<u8>]) {
    for nalu in sps {
        parser.set_stream(nalu);
        if parser.advance_to_next_nalu().is_ok() {
            let _ = parser.parse_sps();
        }
    }
    for nalu in pps {
        parser.set_stream(nalu);
        if parser.advance_to_next_nalu().is_ok() {
            let _ = parser.parse_pps();
        }
    }
}

/// The offset of `sub` inside `base`, when `sub` is a part of `base`.
fn offset_in(base: &[u8], sub: &[u8]) -> Option<usize> {
    let start = (sub.as_ptr() as usize).checked_sub(base.as_ptr() as usize)?;
    let end = start.checked_add(sub.len())?;
    (end <= base.len()).then_some(start)
}

/// `ParseBitDepth`: the bit depth of the luma and chroma samples, from the
/// `bit_depth_luma_minus8` and `bit_depth_chroma_minus8` of the SPS. Returns
/// `None` for a stream the decoder does not support.
fn parse_bit_depth(bit_depth_luma_minus8: i32, bit_depth_chroma_minus8: i32) -> Option<u8> {
    // Spec 7.4.2.1.1.
    if bit_depth_luma_minus8 != bit_depth_chroma_minus8 {
        return None;
    }
    debug_assert!(bit_depth_luma_minus8 >= 0);
    debug_assert!(bit_depth_luma_minus8 <= 6);
    match bit_depth_luma_minus8 {
        0 => Some(8),
        2 => Some(10),
        4 => Some(12),
        6 => Some(14),
        _ => None,
    }
}

/// `IsValidBitDepth`: whether the profile allows the bit depth (spec A.2).
fn is_valid_bit_depth(bit_depth: u8, profile: VideoCodecProfile) -> bool {
    match profile {
        VideoCodecProfile::H264Baseline
        | VideoCodecProfile::H264Main
        | VideoCodecProfile::H264Extended
        | VideoCodecProfile::H264High => bit_depth == 8,
        VideoCodecProfile::H264High10 | VideoCodecProfile::H264High422 => {
            bit_depth == 8 || bit_depth == 10
        }
        VideoCodecProfile::H264High444Predictive => {
            bit_depth == 8 || bit_depth == 10 || bit_depth == 12 || bit_depth == 14
        }
        // Spec G.10.1, and H.10.1.1 and H.10.1.2.
        VideoCodecProfile::H264ScalableBaseline
        | VideoCodecProfile::H264ScalableHigh
        | VideoCodecProfile::H264StereoHigh
        | VideoCodecProfile::H264MultiviewHigh => bit_depth == 8,
        // C++ NOTREACHED. The decoder only passes H.264 profiles, so this is
        // not reached.
        _ => false,
    }
}

/// The `VideoCodecProfile` of an H.264 profile. C++ `ProfileIDCToVideoCodecProfile`.
fn to_video_codec_profile(profile: H264Profile) -> VideoCodecProfile {
    match profile {
        H264Profile::Baseline => VideoCodecProfile::H264Baseline,
        H264Profile::Main => VideoCodecProfile::H264Main,
        H264Profile::Extended => VideoCodecProfile::H264Extended,
        H264Profile::High => VideoCodecProfile::H264High,
        H264Profile::High10 => VideoCodecProfile::H264High10,
        H264Profile::High422 => VideoCodecProfile::H264High422,
        H264Profile::High444Predictive => VideoCodecProfile::H264High444Predictive,
        H264Profile::ScalableBaseline => VideoCodecProfile::H264ScalableBaseline,
        H264Profile::ScalableHigh => VideoCodecProfile::H264ScalableHigh,
        H264Profile::StereoHigh => VideoCodecProfile::H264StereoHigh,
        H264Profile::MultiviewHigh => VideoCodecProfile::H264MultiviewHigh,
    }
}

/// `H264SPS::GetChromaSampling`, as the decoder's `VideoChromaSampling`.
fn sps_chroma_sampling(sps: &H264Sps) -> VideoChromaSampling {
    match sps.chroma_sampling() {
        ChromaSampling::Yuv400 => VideoChromaSampling::K400,
        ChromaSampling::Yuv420 => VideoChromaSampling::K420,
        ChromaSampling::Yuv422 => VideoChromaSampling::K422,
        ChromaSampling::Yuv444 => VideoChromaSampling::K444,
        ChromaSampling::Unknown => VideoChromaSampling::Unknown,
    }
}

/// `H264SPS::GetColorSpace`: the colour space the SPS signals, or an
/// unspecified one.
fn sps_color_space(sps: &H264Sps) -> VideoColorSpace {
    if sps.colour_description_present_flag {
        let range = if sps.video_full_range_flag {
            ui_gfx_s3::color_space::RangeID::Full
        } else {
            ui_gfx_s3::color_space::RangeID::Limited
        };
        VideoColorSpace::new(
            get_primary_id(sps.colour_primaries),
            get_transfer_id(sps.transfer_characteristics),
            get_matrix_id(sps.matrix_coefficients),
            range,
        )
    } else {
        VideoColorSpace::default()
    }
}

/// `ShiftRightAndInsert`: shifts the entries from `from` to `to` one place to
/// the right and puts `pic` at `from`. The list ends up with `to + 2` entries.
///
/// # Panics
///
/// If `from > to`. The caller keeps `from <= to`.
fn shift_right_and_insert(v: &mut RefPicList, from: usize, to: usize, pic: H264PictureRef) {
    assert!(from <= to, "ShiftRightAndInsert needs from <= to");
    v.resize(to + 2, None);
    for i in ((from + 1)..=(to + 1)).rev() {
        let prev = v.get(i - 1).cloned().flatten();
        if let Some(slot) = v.get_mut(i) {
            *slot = prev;
        }
    }
    if let Some(slot) = v.get_mut(from) {
        *slot = Some(pic);
    }
}

fn pic_num_of(pic: &H264PictureRef) -> i32 {
    pic.borrow().pic_num
}

fn long_term_pic_num_of(pic: &H264PictureRef) -> i32 {
    pic.borrow().long_term_pic_num
}

fn poc_of(pic: &H264PictureRef) -> i32 {
    pic.borrow().pic_order_cnt
}

/// `std::ranges::equal` on two lists of pictures, which compares the pointers.
fn same_pictures(a: &[H264PictureRef], b: &[H264PictureRef]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| Rc::ptr_eq(x, y))
}

/// Puts the pictures of a list in the reference list form, where every entry
/// is set.
fn to_ref_pic_list(pics: H264PictureVector) -> RefPicList {
    pics.into_iter().map(Some).collect()
}

/// Makes a picture for the DPB or for a decode. C++ `base::MakeRefCounted<H264Picture>()`.
fn new_pic() -> H264PictureRef {
    Rc::new(RefCell::new(H264Picture::default()))
}

/// `H264Decoder`: decodes an H.264 Annex-B stream and gives the frames to an
/// accelerator. Must be used from one thread.
pub struct H264Decoder {
    state: State,
    /// The colour space of the container.
    container_color_space: VideoColorSpace,
    /// The parameter sets of the stream.
    params: ParamSets,
    /// The buffer most recently passed to `set_stream`.
    decoder_buffer: Option<Rc<DecoderBuffer>>,
    /// Where the next NAL unit starts in `decoder_buffer`.
    stream_pos: usize,
    /// Set by `set_stream`, cleared once the accelerator has been told.
    decoder_buffer_has_been_changed: bool,
    /// Secure handle of the buffer, when it has one.
    secure_handle: u64,
    /// Stream id given to `set_stream`, which the pictures carry.
    stream_id: i32,
    /// Decoded picture buffer.
    dpb: H264DPB,
    /// The picture being decoded.
    curr_pic: Option<H264PictureRef>,
    /// Reference picture lists, constructed for each frame.
    ref_pic_list_p0: RefPicList,
    ref_pic_list_b0: RefPicList,
    ref_pic_list_b1: RefPicList,

    // Global state values, needed in decoding. See spec.
    max_frame_num: i32,
    max_pic_num: i32,
    max_long_term_frame_idx: i32,
    max_num_reorder_frames: usize,

    prev_frame_num: i32,
    prev_ref_frame_num: i32,
    prev_frame_num_offset: i32,
    prev_has_memmgmnt5: bool,

    // Values related to the previously decoded reference picture.
    prev_ref_has_memmgmnt5: bool,
    prev_ref_top_field_order_cnt: i32,
    prev_ref_pic_order_cnt_msb: i32,
    prev_ref_pic_order_cnt_lsb: i32,
    prev_ref_field: H264PictureField,

    // Currently active SPS and PPS.
    curr_sps_id: i32,
    curr_pps_id: i32,
    /// The last PPS that was parsed.
    last_parsed_pps_id: i32,

    /// The NAL unit being processed.
    curr_nalu: Option<CurrNalu>,
    /// The slice header being processed.
    curr_slice_hdr: Option<Box<H264SliceHeader>>,

    /// Set only after a recovery point SEI message following a reset.
    recovery_frame_num: Option<i32>,
    /// A value in the recovery point SEI message, to compute `recovery_frame_num`
    /// later.
    recovery_frame_cnt: Option<i32>,

    /// Output picture size.
    pic_size: Size,
    /// Output visible cropping rect.
    visible_rect: Rect,
    /// Profile of the input bitstream.
    profile: VideoCodecProfile,
    /// Bit depth of the input bitstream.
    bit_depth: u8,
    /// Chroma subsampling format of the input bitstream.
    chroma_sampling: VideoChromaSampling,
    /// Video picture colour space of the input bitstream.
    picture_color_space: VideoColorSpace,
    /// HDR metadata in the bitstream.
    hdr_metadata_bitstream: HdrMetadata,

    /// PicOrderCount of the previously output frame.
    last_output_poc: i32,

    accelerator: Box<dyn H264Accelerator>,
    /// Whether the accelerator uses reference lists.
    requires_ref_lists: bool,
}

impl H264Decoder {
    /// Creates a decoder. C++ `H264Decoder::H264Decoder`.
    pub fn new(
        accelerator: Box<dyn H264Accelerator>,
        profile: VideoCodecProfile,
        container_color_space: VideoColorSpace,
    ) -> Self {
        let requires_ref_lists = accelerator.requires_ref_lists();
        let mut decoder = Self {
            state: State::NeedStreamMetadata,
            container_color_space,
            params: ParamSets::default(),
            decoder_buffer: None,
            stream_pos: 0,
            decoder_buffer_has_been_changed: false,
            secure_handle: 0,
            stream_id: -1,
            dpb: H264DPB::default(),
            curr_pic: None,
            ref_pic_list_p0: RefPicList::new(),
            ref_pic_list_b0: RefPicList::new(),
            ref_pic_list_b1: RefPicList::new(),
            max_frame_num: 0,
            max_pic_num: 0,
            max_long_term_frame_idx: 0,
            max_num_reorder_frames: 0,
            prev_frame_num: -1,
            prev_ref_frame_num: -1,
            prev_frame_num_offset: -1,
            prev_has_memmgmnt5: false,
            prev_ref_has_memmgmnt5: false,
            prev_ref_top_field_order_cnt: -1,
            prev_ref_pic_order_cnt_msb: -1,
            prev_ref_pic_order_cnt_lsb: -1,
            prev_ref_field: H264PictureField::FieldNone,
            curr_sps_id: -1,
            curr_pps_id: -1,
            last_parsed_pps_id: 0,
            curr_nalu: None,
            curr_slice_hdr: None,
            recovery_frame_num: None,
            recovery_frame_cnt: None,
            pic_size: Size::default(),
            visible_rect: Rect::default(),
            // The C++ has a note here about setting the profile to unknown. Kept as in C++.
            profile,
            bit_depth: 0,
            chroma_sampling: VideoChromaSampling::Unknown,
            picture_color_space: VideoColorSpace::default(),
            hdr_metadata_bitstream: HdrMetadata::default(),
            last_output_poc: i32::MIN,
            accelerator,
            requires_ref_lists,
        };
        decoder.reset();
        decoder
    }

    /// `H264Decoder::Reset`. Also the `AcceleratedVideoDecoder::reset` of this type.
    pub fn reset(&mut self) {
        self.curr_pic = None;
        self.curr_nalu = None;
        self.curr_slice_hdr = None;
        self.curr_sps_id = -1;
        self.curr_pps_id = -1;

        self.prev_frame_num = -1;
        self.prev_ref_frame_num = -1;
        self.prev_frame_num_offset = -1;
        self.prev_has_memmgmnt5 = false;

        self.prev_ref_has_memmgmnt5 = false;
        self.prev_ref_top_field_order_cnt = -1;
        self.prev_ref_pic_order_cnt_msb = -1;
        self.prev_ref_pic_order_cnt_lsb = -1;
        self.prev_ref_field = H264PictureField::FieldNone;

        self.ref_pic_list_p0.clear();
        self.ref_pic_list_b0.clear();
        self.ref_pic_list_b1.clear();
        self.dpb.clear();
        // The C++ parser loses its stream here, but keeps its parameter sets.
        self.stream_pos = 0;
        self.accelerator.reset();
        self.last_output_poc = i32::MIN;

        self.recovery_frame_num = None;
        self.recovery_frame_cnt = None;

        self.decoder_buffer = None;
        self.secure_handle = 0;

        // If stream metadata was already parsed, decoding can resume without an
        // SPS: at the first IDR slice, or at the first slice after a recovery
        // point SEI.
        if self.state != State::NeedStreamMetadata && self.state != State::Error {
            self.state = State::AfterReset;
        }
    }

    /// `H264Decoder::PrepareRefPicLists`.
    fn prepare_ref_pic_lists(&mut self) {
        self.construct_reference_pic_lists_p();
        self.construct_reference_pic_lists_b();
    }

    /// `H264Decoder::ModifyReferencePicLists`: builds the lists for a slice,
    /// after the reordering of `modify_reference_pic_list`.
    fn modify_reference_pic_lists(
        &self,
        slice_hdr: &H264SliceHeader,
        ref_pic_list0: &mut RefPicList,
        ref_pic_list1: &mut RefPicList,
    ) -> bool {
        ref_pic_list0.clear();
        ref_pic_list1.clear();

        // Fill reference picture lists for B and S/SP slices.
        if slice_hdr.is_p_slice() || slice_hdr.is_sp_slice() {
            *ref_pic_list0 = self.ref_pic_list_p0.clone();
            return self.modify_reference_pic_list(slice_hdr, 0, ref_pic_list0);
        } else if slice_hdr.is_b_slice() {
            *ref_pic_list0 = self.ref_pic_list_b0.clone();
            *ref_pic_list1 = self.ref_pic_list_b1.clone();
            return self.modify_reference_pic_list(slice_hdr, 0, ref_pic_list0)
                && self.modify_reference_pic_list(slice_hdr, 1, ref_pic_list1);
        }

        true
    }

    /// `H264Decoder::StoreDPBPicForTesting`.
    pub fn store_dpb_pic_for_testing(&mut self, pic: H264PictureRef) {
        self.dpb.set_max_num_pics(self.dpb.max_num_pics() + 1);
        self.dpb.store_pic(pic);
    }

    /// `H264Decoder::ModifyReferencePicListsForTesting`: sets the reference lists
    /// of the decoder to the given ones, then reorders them for the slice.
    pub fn modify_reference_pic_lists_for_testing(
        &mut self,
        slice_hdr: &H264SliceHeader,
        ref_pic_list0: &mut RefPicList,
        ref_pic_list1: &mut RefPicList,
    ) -> bool {
        if slice_hdr.is_p_slice() || slice_hdr.is_sp_slice() {
            self.ref_pic_list_p0 = ref_pic_list0.clone();
        } else {
            self.ref_pic_list_b0 = ref_pic_list0.clone();
            self.ref_pic_list_b1 = ref_pic_list1.clone();
        }
        self.modify_reference_pic_lists(slice_hdr, ref_pic_list0, ref_pic_list1)
    }

    /// `H264Decoder::SetCurrPicForTesting`.
    pub fn set_curr_pic_for_testing(&mut self, pic: H264PictureRef) {
        self.curr_pic = Some(pic);
    }

    /// `H264Decoder::DecodePicture`: submits the decode of the current picture.
    /// C++ DCHECKs that there is one. Here it fails when there is none.
    fn decode_picture(&mut self) -> H264AcceleratorStatus {
        match self.curr_pic.clone() {
            Some(pic) => self.accelerator.submit_decode(pic),
            None => H264AcceleratorStatus::Fail,
        }
    }

    /// `H264Decoder::InitNonexistingPicture`: a "non-existing" picture (spec)
    /// for the gap in `frame_num`.
    fn init_nonexisting_picture(&mut self, pic: &H264PictureRef, frame_num: i32) -> bool {
        {
            let mut p = pic.borrow_mut();
            p.nonexisting = true;
            p.nal_ref_idc = 1;
            p.frame_num = frame_num;
            p.pic_num = frame_num;
            p.adaptive_ref_pic_marking_mode_flag = false;
            p.r#ref = true;
            p.long_term_reference_flag = false;
            p.field = H264PictureField::FieldNone;
        }
        self.calculate_pic_order_counts(pic)
    }

    /// `H264Decoder::InitCurrPicture`.
    fn init_curr_picture(&mut self, slice_hdr: &H264SliceHeader) -> bool {
        let Some(pic) = self.curr_pic.clone() else {
            return false;
        };
        let sps = self
            .params
            .sps
            .get(&self.curr_sps_id)
            .map(|(sps, _)| sps.clone());
        {
            let mut p = pic.borrow_mut();
            if !fill_h264_picture_from_slice_header(sps.as_ref(), slice_hdr, &mut p) {
                return false;
            }
        }

        if !self.calculate_pic_order_counts(&pic) {
            return false;
        }

        let mut p = pic.borrow_mut();
        p.long_term_reference_flag = slice_hdr.long_term_reference_flag;
        p.adaptive_ref_pic_marking_mode_flag = slice_hdr.adaptive_ref_pic_marking_mode_flag;

        // If the slice header says reference marking runs after this picture is
        // decoded, keep the data it needs.
        if slice_hdr.adaptive_ref_pic_marking_mode_flag {
            p.ref_pic_marking = slice_hdr.ref_pic_marking;
        }

        p.set_visible_rect(self.visible_rect);
        p.set_bitstream_id(self.stream_id);

        true
    }
}

impl H264Decoder {
    /// `H264Decoder::UpdatePicNums`: updates the picture numbers of the reference
    /// pictures in the DPB, for a picture with `frame_num`.
    fn update_pic_nums(&mut self, frame_num: i32) {
        for pic in self.dpb.iter() {
            let mut p = pic.borrow_mut();
            if !p.r#ref {
                continue;
            }

            // 8.2.4.1. Assumes non-interlaced stream.
            debug_assert_eq!(p.field, H264PictureField::FieldNone);
            if p.long_term {
                p.long_term_pic_num = p.long_term_frame_idx;
            } else {
                p.frame_num_wrap = if p.frame_num > frame_num {
                    p.frame_num - self.max_frame_num
                } else {
                    p.frame_num
                };
                p.pic_num = p.frame_num_wrap;
            }
        }
    }

    /// `H264Decoder::ConstructReferencePicListsP`: the list for P slices (8.2.4.2.1),
    /// with short-term pictures by descending `pic_num`, then long-term pictures
    /// by ascending `long_term_pic_num`.
    fn construct_reference_pic_lists_p(&mut self) {
        let mut list = H264PictureVector::new();
        self.dpb.get_short_term_ref_pics_appending(&mut list);
        let num_short_refs = list.len();

        // Sort the short-term pictures by descending pic_num.
        list.sort_by_key(|b| std::cmp::Reverse(pic_num_of(b)));

        // Then add the long-term pictures, sorted by long_term_pic_num.
        self.dpb.get_long_term_ref_pics_appending(&mut list);
        if let Some(tail) = list.get_mut(num_short_refs..) {
            tail.sort_by_key(long_term_pic_num_of);
        }
        self.ref_pic_list_p0 = to_ref_pic_list(list);
    }

    /// `H264Decoder::ConstructReferencePicListsB`: the two lists for B slices
    /// (8.2.4.2.3 and 8.2.4.2.4).
    fn construct_reference_pic_lists_b(&mut self) {
        let curr_poc = self.curr_pic.as_ref().map(poc_of);

        // RefPicList0: short-term pictures with a POC before the current one by
        // descending POC, then those after it by ascending POC, then long-term
        // pictures by ascending long_term_pic_num.
        let mut list0 = H264PictureVector::new();
        self.dpb.get_short_term_ref_pics_appending(&mut list0);
        let num_short_refs = list0.len();

        // Sort ascending. This puts the pictures before the current one in
        // place, and the rest in order.
        list0.sort_by_key(poc_of);

        // The first picture with a POC after the current one ends the part
        // sorted descending.
        let split = list0.partition_point(|pic| curr_poc.is_none_or(|poc| poc_of(pic) <= poc));
        if let Some(head) = list0.get_mut(..split) {
            head.sort_by_key(|b| std::cmp::Reverse(poc_of(b)));
        }

        self.dpb.get_long_term_ref_pics_appending(&mut list0);
        if let Some(tail) = list0.get_mut(num_short_refs..) {
            tail.sort_by_key(long_term_pic_num_of);
        }

        // RefPicList1: short-term pictures with a POC after the current one by
        // ascending POC, then those before it by descending POC, then long-term
        // pictures by ascending long_term_pic_num.
        let mut list1 = H264PictureVector::new();
        self.dpb.get_short_term_ref_pics_appending(&mut list1);
        let num_short_refs = list1.len();

        // Sort descending.
        list1.sort_by_key(|b| std::cmp::Reverse(poc_of(b)));

        // The first picture with a POC before the current one ends the part
        // sorted ascending.
        let split = list1.partition_point(|pic| curr_poc.is_none_or(|poc| poc_of(pic) >= poc));
        if let Some(head) = list1.get_mut(..split) {
            head.sort_by_key(poc_of);
        }

        self.dpb.get_long_term_ref_pics_appending(&mut list1);
        if let Some(tail) = list1.get_mut(num_short_refs..) {
            tail.sort_by_key(long_term_pic_num_of);
        }

        // If the two lists are the same, swap the first two entries of
        // RefPicList1 (spec 8.2.4.2.3).
        if list1.len() > 1 && same_pictures(&list0, &list1) {
            list1.swap(0, 1);
        }

        self.ref_pic_list_b0 = to_ref_pic_list(list0);
        self.ref_pic_list_b1 = to_ref_pic_list(list1);
    }

    /// `H264Decoder::PicNumF` (8.2.4).
    fn pic_num_f(&self, pic: &H264Picture) -> i32 {
        if !pic.long_term {
            pic.pic_num
        } else {
            self.max_pic_num
        }
    }

    /// `H264Decoder::LongTermPicNumF` (8.2.4).
    fn long_term_pic_num_f(&self, pic: &H264Picture) -> i32 {
        if pic.r#ref && pic.long_term {
            pic.long_term_pic_num
        } else {
            2 * (self.max_long_term_frame_idx + 1)
        }
    }

    /// `H264Decoder::ModifyReferencePicList`: reorders one list for the slice
    /// (8.2.4.3). `list` is 0 or 1.
    fn modify_reference_pic_list(
        &self,
        slice_hdr: &H264SliceHeader,
        list: usize,
        ref_pic_listx: &mut RefPicList,
    ) -> bool {
        let (ref_pic_list_modification_flag_lx, num_ref_idx_lx_active_minus1, list_mod) =
            if list == 0 {
                (
                    slice_hdr.ref_pic_list_modification_flag_l0,
                    slice_hdr.num_ref_idx_l0_active_minus1,
                    &slice_hdr.ref_list_l0_modifications,
                )
            } else {
                (
                    slice_hdr.ref_pic_list_modification_flag_l1,
                    slice_hdr.num_ref_idx_l1_active_minus1,
                    &slice_hdr.ref_list_l1_modifications,
                )
            };

        // Resize the list to the size the slice header asks for. The stream may
        // ask for more entries than the references that exist. Those entries
        // are not references and stay empty. A negative count is rejected here,
        // where C++ has a DCHECK and then a resize to a huge size.
        let Some(final_len) = usize::try_from(num_ref_idx_lx_active_minus1)
            .ok()
            .and_then(|n| n.checked_add(1))
        else {
            return false;
        };
        let last = final_len - 1;
        ref_pic_listx.resize(final_len, None);

        if !ref_pic_list_modification_flag_lx {
            return true;
        }

        // Spec 8.2.4.3: reorder the pictures on the list as the stream says.
        let mut pic_num_lx_pred = self.curr_pic.as_ref().map_or(0, |pic| pic.borrow().pic_num);
        let curr_pic_num = pic_num_lx_pred;
        let mut ref_idx_lx: usize = 0;
        for mod_entry in list_mod {
            if mod_entry.modification_of_pic_nums_idc == 3 {
                // End of modification list.
                break;
            }
            match mod_entry.modification_of_pic_nums_idc {
                0 | 1 => {
                    // Modify short reference picture position.
                    let Some(abs_diff_pic_num_minus1) = mod_entry.abs_diff_pic_num_minus1() else {
                        return false;
                    };
                    let abs_diff = abs_diff_pic_num_minus1.wrapping_add(1);
                    let pic_num_lx_no_wrap = if mod_entry.modification_of_pic_nums_idc == 0 {
                        // Subtract the given value from the predicted PicNum, and
                        // wrap around MaxPicNum if the result is below zero.
                        let v = pic_num_lx_pred.wrapping_sub(abs_diff);
                        if v < 0 {
                            v.wrapping_add(self.max_pic_num)
                        } else {
                            v
                        }
                    } else {
                        // Add the given value, and wrap around MaxPicNum if the
                        // result is at least MaxPicNum.
                        let v = pic_num_lx_pred.wrapping_add(abs_diff);
                        if v >= self.max_pic_num {
                            v.wrapping_sub(self.max_pic_num)
                        } else {
                            v
                        }
                    };

                    // For use in the next iteration.
                    pic_num_lx_pred = pic_num_lx_no_wrap;

                    let pic_num_lx = if pic_num_lx_no_wrap > curr_pic_num {
                        pic_num_lx_no_wrap.wrapping_sub(self.max_pic_num)
                    } else {
                        pic_num_lx_no_wrap
                    };

                    debug_assert!(final_len < REF_LIST_SIZE + 1);
                    let Some(pic) = self.dpb.get_short_ref_pic_by_pic_num(pic_num_lx) else {
                        // Malformed stream: no picture with this pic num.
                        return false;
                    };

                    if ref_idx_lx > last {
                        // The bounds of the list do not match the stream.
                        return false;
                    }

                    shift_right_and_insert(ref_pic_listx, ref_idx_lx, last, pic);
                    ref_idx_lx += 1;

                    let mut dst = ref_idx_lx;
                    for src in ref_idx_lx..=(last + 1) {
                        let src_entry = ref_pic_listx.get(src).cloned().flatten();
                        let src_pic_num_lx = src_entry
                            .as_ref()
                            .map_or(-1, |src_pic| self.pic_num_f(&src_pic.borrow()));
                        if src_pic_num_lx != pic_num_lx {
                            if let Some(slot) = ref_pic_listx.get_mut(dst) {
                                *slot = src_entry;
                            }
                            dst += 1;
                        }
                    }
                }
                2 => {
                    // Modify long term reference picture position.
                    let Some(long_term_pic_num) = mod_entry.long_term_pic_num() else {
                        return false;
                    };
                    let Some(pic) = self
                        .dpb
                        .get_long_ref_pic_by_long_term_pic_num(long_term_pic_num)
                    else {
                        // Malformed stream: no picture with this long term pic num.
                        return false;
                    };
                    shift_right_and_insert(ref_pic_listx, ref_idx_lx, last, pic);
                    ref_idx_lx += 1;

                    let mut dst = ref_idx_lx;
                    for src in ref_idx_lx..=(last + 1) {
                        let src_entry = ref_pic_listx.get(src).cloned().flatten();
                        let keep = src_entry.as_ref().is_none_or(|picptr| {
                            self.long_term_pic_num_f(&picptr.borrow()) != long_term_pic_num
                        });
                        if keep {
                            if let Some(slot) = ref_pic_listx.get_mut(dst) {
                                *slot = src_entry;
                            }
                            dst += 1;
                        }
                    }
                }
                _ => {
                    // Invalid value, which may be recoverable. C++ logs it and
                    // goes on with the next entry.
                }
            }
        }

        // The loop above keeps one extra entry while it works. Cut the list back
        // to its final size.
        ref_pic_listx.resize(final_len, None);
        true
    }

    /// `H264Decoder::OutputPic`: outputs a picture, if it is not a non-existing one.
    fn output_pic(&mut self, pic: H264PictureRef) -> bool {
        {
            let mut p = pic.borrow_mut();
            debug_assert!(!p.outputted);
            p.outputted = true;

            // Set the colour space for the picture.
            p.set_colorspace(self.picture_color_space);
        }

        if pic.borrow().nonexisting {
            return true;
        }

        let poc = pic.borrow().pic_order_cnt;
        // C++ logs when the output is out of order, which means a broken stream.
        self.last_output_poc = poc;

        self.accelerator.output_picture(pic)
    }

    /// `H264Decoder::ClearDPB`: removes all pictures from the DPB.
    fn clear_dpb(&mut self) {
        // Clear the DPB contents, marking the pictures as unused first.
        self.dpb.clear();
        self.last_output_poc = i32::MIN;
    }

    /// `H264Decoder::OutputAllRemainingPics`: outputs the pictures that are
    /// waiting, in POC order.
    fn output_all_remaining_pics(&mut self) -> bool {
        // Output all pictures that are waiting to be output.
        if self.finish_prev_frame_if_present() != H264AcceleratorStatus::Ok {
            return false;
        }

        let mut to_output = H264PictureVector::new();
        self.dpb.get_not_outputted_pics_appending(&mut to_output);
        // Sort them by ascending POC to output in order.
        to_output.sort_by_key(poc_of);

        for pic in to_output {
            if !self.output_pic(pic) {
                return false;
            }
        }
        true
    }

    /// `H264Decoder::Flush`. Also the `AcceleratedVideoDecoder::flush` of this type.
    pub fn flush(&mut self) -> bool {
        if !self.output_all_remaining_pics() {
            return false;
        }
        self.clear_dpb();
        true
    }
}

impl H264Decoder {
    /// `H264Decoder::CalculatePicOrderCounts` (spec 8.2.1). Returns false when the
    /// counts are not valid or the SPS is missing.
    fn calculate_pic_order_counts(&mut self, pic: &H264PictureRef) -> bool {
        let Some(sps) = self
            .params
            .sps
            .get(&self.curr_sps_id)
            .map(|(sps, _)| sps.clone())
        else {
            return false;
        };
        let mut p = pic.borrow_mut();

        match p.pic_order_cnt_type {
            0 => {
                // See spec 8.2.1.1.
                let (prev_pic_order_cnt_msb, prev_pic_order_cnt_lsb) = if p.idr {
                    (0, 0)
                } else if self.prev_ref_has_memmgmnt5 {
                    (0, self.prev_ref_top_field_order_cnt)
                } else {
                    (
                        self.prev_ref_pic_order_cnt_msb,
                        self.prev_ref_pic_order_cnt_lsb,
                    )
                };

                let max_pic_order_cnt_lsb = 1i32.wrapping_shl(
                    (sps.log2_max_pic_order_cnt_lsb_minus4 + 4)
                        .max(0)
                        .unsigned_abs(),
                );
                debug_assert_ne!(max_pic_order_cnt_lsb, 0);
                let half = max_pic_order_cnt_lsb / 2;
                let msb: Option<i32> = if p.pic_order_cnt_lsb < prev_pic_order_cnt_lsb
                    && prev_pic_order_cnt_lsb.wrapping_sub(p.pic_order_cnt_lsb) >= half
                {
                    prev_pic_order_cnt_msb.checked_add(max_pic_order_cnt_lsb)
                } else if p.pic_order_cnt_lsb > prev_pic_order_cnt_lsb
                    && p.pic_order_cnt_lsb.wrapping_sub(prev_pic_order_cnt_lsb) > half
                {
                    prev_pic_order_cnt_msb.checked_sub(max_pic_order_cnt_lsb)
                } else {
                    Some(prev_pic_order_cnt_msb)
                };

                let top_field_order_cnt = msb.and_then(|m| m.checked_add(p.pic_order_cnt_lsb));
                let bottom_field_order_cnt =
                    top_field_order_cnt.and_then(|t| t.checked_add(p.delta_pic_order_cnt_bottom));

                let (Some(msb), Some(top), Some(bottom)) =
                    (msb, top_field_order_cnt, bottom_field_order_cnt)
                else {
                    // Invalid pic_order_cnt (type 0).
                    return false;
                };
                p.pic_order_cnt_msb = msb;
                p.top_field_order_cnt = top;
                p.bottom_field_order_cnt = bottom;
            }
            1 => {
                // See spec 8.2.1.2.
                if self.prev_has_memmgmnt5 {
                    self.prev_frame_num_offset = 0;
                }

                let frame_num_offset = if p.idr {
                    Some(0)
                } else if self.prev_frame_num > p.frame_num {
                    self.prev_frame_num_offset.checked_add(self.max_frame_num)
                } else {
                    Some(self.prev_frame_num_offset)
                };
                let Some(frame_num_offset) = frame_num_offset else {
                    return false;
                };

                p.frame_num_offset = frame_num_offset;

                let abs_frame_num: Option<i32> = if sps.num_ref_frames_in_pic_order_cnt_cycle != 0 {
                    frame_num_offset.checked_add(p.frame_num)
                } else {
                    Some(0)
                };
                let Some(mut abs_frame_num_val) = abs_frame_num else {
                    return false;
                };

                if p.nal_ref_idc == 0 && abs_frame_num_val > 0 {
                    abs_frame_num_val -= 1;
                }

                let mut expected_pic_order_cnt: Option<i32> = Some(0);
                if abs_frame_num_val > 0 {
                    if sps.num_ref_frames_in_pic_order_cnt_cycle == 0 {
                        // Invalid num_ref_frames_in_pic_order_cnt_cycle.
                        return false;
                    }

                    let cycle = sps.num_ref_frames_in_pic_order_cnt_cycle;
                    let pic_order_cnt_cycle_cnt = (abs_frame_num_val - 1) / cycle;
                    let frame_num_in_pic_order_cnt_cycle = (abs_frame_num_val - 1) % cycle;

                    expected_pic_order_cnt = pic_order_cnt_cycle_cnt
                        .checked_mul(sps.expected_delta_per_pic_order_cnt_cycle);

                    // frame_num_in_pic_order_cnt_cycle is verified < 255 in the parser.
                    for i in 0..=frame_num_in_pic_order_cnt_cycle {
                        let offset = usize::try_from(i)
                            .ok()
                            .and_then(|i| sps.offset_for_ref_frame.get(i).copied());
                        expected_pic_order_cnt = expected_pic_order_cnt
                            .and_then(|e| offset.and_then(|o| e.checked_add(o)));
                    }
                }

                if p.nal_ref_idc == 0 {
                    expected_pic_order_cnt = expected_pic_order_cnt
                        .and_then(|e| e.checked_add(sps.offset_for_non_ref_pic));
                }

                let top_field_order_cnt =
                    expected_pic_order_cnt.and_then(|e| e.checked_add(p.delta_pic_order_cnt0));
                let bottom_field_order_cnt = top_field_order_cnt.and_then(|t| {
                    t.checked_add(sps.offset_for_top_to_bottom_field)
                        .and_then(|t| t.checked_add(p.delta_pic_order_cnt1))
                });

                let Some(top) = top_field_order_cnt else {
                    // Invalid top_field_order_cnt.
                    return false;
                };
                let Some(bottom) = bottom_field_order_cnt else {
                    // Invalid bottom_field_order_cnt.
                    return false;
                };

                p.top_field_order_cnt = top;
                p.bottom_field_order_cnt = bottom;
            }
            2 => {
                // See spec 8.2.1.3.
                if self.prev_has_memmgmnt5 {
                    self.prev_frame_num_offset = 0;
                }

                let frame_num_offset = if p.idr {
                    Some(0)
                } else if self.prev_frame_num > p.frame_num {
                    self.prev_frame_num_offset.checked_add(self.max_frame_num)
                } else {
                    Some(self.prev_frame_num_offset)
                };
                let Some(frame_num_offset) = frame_num_offset else {
                    return false;
                };

                p.frame_num_offset = frame_num_offset;

                let sum = frame_num_offset.checked_add(p.frame_num);
                let temp_pic_order_cnt = if p.idr {
                    Some(0)
                } else if p.nal_ref_idc == 0 {
                    sum.and_then(|s| s.checked_mul(2))
                        .and_then(|v| v.checked_sub(1))
                } else {
                    sum.and_then(|s| s.checked_mul(2))
                };
                let Some(temp) = temp_pic_order_cnt else {
                    // Invalid temp_pic_order_cnt.
                    return false;
                };

                p.top_field_order_cnt = temp;
                p.bottom_field_order_cnt = temp;
            }
            _ => {
                // Invalid pic_order_cnt_type.
                return false;
            }
        }

        p.pic_order_cnt = p.top_field_order_cnt.min(p.bottom_field_order_cnt);
        true
    }

    /// `H264Decoder::HandleMemoryManagementOps` (spec 8.2.5.4).
    fn handle_memory_management_ops(&mut self, pic: &H264PictureRef) -> bool {
        for i in 0..REF_LIST_SIZE {
            // Code below does not support interlaced stream (per-field pictures).
            let marking = pic.borrow().ref_pic_marking[i];

            match marking.memory_mgmnt_control_operation {
                0 => {
                    // Normal end of operations' specification.
                    return true;
                }
                1 => {
                    // Mark a short term reference picture as unused, so that it
                    // can be removed once it is output.
                    let pic_num_x =
                        pic.borrow().pic_num - (marking.difference_of_pic_nums_minus1 + 1);
                    // The picture may be missing: the network may have dropped it,
                    // or the stream may be broken. The later operations are still
                    // safe to run, so this is not an error.
                    if let Some(to_mark) = self.dpb.get_short_ref_pic_by_pic_num(pic_num_x) {
                        to_mark.borrow_mut().r#ref = false;
                    }
                }
                2 => {
                    // Mark a long term reference picture as unused, so that it can
                    // be removed once it is output.
                    let Some(to_mark) = self
                        .dpb
                        .get_long_ref_pic_by_long_term_pic_num(marking.long_term_pic_num)
                    else {
                        return false;
                    };
                    to_mark.borrow_mut().r#ref = false;
                }
                3 => {
                    // Mark a short term reference picture as a long term one.
                    let pic_num_x =
                        pic.borrow().pic_num - (marking.difference_of_pic_nums_minus1 + 1);
                    let Some(to_mark) = self.dpb.get_short_ref_pic_by_pic_num(pic_num_x) else {
                        return false;
                    };
                    debug_assert!({
                        let t = to_mark.borrow();
                        t.r#ref && !t.long_term
                    });

                    if let Some(long_term_mark) = self
                        .dpb
                        .get_long_ref_pic_by_long_term_idx(marking.long_term_frame_idx)
                    {
                        long_term_mark.borrow_mut().r#ref = false;
                    }

                    let mut t = to_mark.borrow_mut();
                    t.long_term = true;
                    t.long_term_frame_idx = marking.long_term_frame_idx;
                }
                4 => {
                    // Unmark all reference pictures with a long_term_frame_idx over
                    // the new maximum.
                    self.max_long_term_frame_idx = marking.max_long_term_frame_idx_plus1 - 1;
                    let mut long_terms = H264PictureVector::new();
                    self.dpb.get_long_term_ref_pics_appending(&mut long_terms);
                    for long_term_pic in &long_terms {
                        let mut lt = long_term_pic.borrow_mut();
                        debug_assert!(lt.r#ref && lt.long_term);
                        if lt.long_term_frame_idx > self.max_long_term_frame_idx {
                            lt.r#ref = false;
                        }
                    }
                }
                5 => {
                    // Unmark all reference pictures.
                    self.dpb.mark_all_unused_for_ref();
                    self.max_long_term_frame_idx = -1;
                    pic.borrow_mut().mem_mgmt_5 = true;
                }
                6 => {
                    // Replace the long term reference pictures with the current
                    // picture. First unmark any with this long_term_frame_idx.
                    let mut long_terms = H264PictureVector::new();
                    self.dpb.get_long_term_ref_pics_appending(&mut long_terms);
                    for long_term_pic in &long_terms {
                        let mut lt = long_term_pic.borrow_mut();
                        debug_assert!(lt.r#ref && lt.long_term);
                        if lt.long_term_frame_idx == marking.long_term_frame_idx {
                            lt.r#ref = false;
                        }
                    }

                    // Then mark the current one instead.
                    let mut p = pic.borrow_mut();
                    p.r#ref = true;
                    p.long_term = true;
                    p.long_term_frame_idx = marking.long_term_frame_idx;
                }
                _ => {
                    // The parser only gives values 0 to 6, so this is not reached.
                }
            }
        }

        true
    }

    /// `H264Decoder::ReferencePictureMarking`: keeps the DPB from overflowing,
    /// by the stream's own instructions or by a sliding window (spec 8.2.5.1).
    fn reference_picture_marking(&mut self, pic: &H264PictureRef) -> bool {
        let (idr, long_term_reference_flag, adaptive_ref_pic_marking_mode_flag, nonexisting) = {
            let p = pic.borrow();
            (
                p.idr,
                p.long_term_reference_flag,
                p.adaptive_ref_pic_marking_mode_flag,
                p.nonexisting,
            )
        };

        // If the current picture is an IDR, all reference pictures are unmarked.
        if idr {
            self.dpb.mark_all_unused_for_ref();

            let mut p = pic.borrow_mut();
            if long_term_reference_flag {
                p.long_term = true;
                p.long_term_frame_idx = 0;
                self.max_long_term_frame_idx = 0;
            } else {
                p.long_term = false;
                self.max_long_term_frame_idx = -1;
            }

            return true;
        }

        // Not an IDR. If the stream says how to discard pictures and mark or
        // unmark reference pictures, do so. Otherwise use the sliding window.
        if adaptive_ref_pic_marking_mode_flag {
            debug_assert!(!nonexisting);
            self.handle_memory_management_ops(pic)
        } else {
            self.sliding_window_picture_marking()
        }
    }

    /// `H264Decoder::SlidingWindowPictureMarking` (spec 8.2.5.3).
    fn sliding_window_picture_marking(&mut self) -> bool {
        let Some(max_num_ref_frames) = self
            .params
            .sps
            .get(&self.curr_sps_id)
            .map(|(sps, _)| sps.max_num_ref_frames)
        else {
            return false;
        };

        // Ensure the DPB does not overflow by discarding the oldest picture.
        let num_ref_pics = self.dpb.count_ref_pics();
        let effective_max_num_ref_frames = max_num_ref_frames.max(1);
        if num_ref_pics == effective_max_num_ref_frames {
            // The maximum number of reference pictures is reached, so unmark the
            // short-term picture with the smallest frame_num_wrap.
            let Some(to_unmark) = self.dpb.get_lowest_frame_num_wrap_short_ref_pic() else {
                return false;
            };
            to_unmark.borrow_mut().r#ref = false;
        } else if num_ref_pics > effective_max_num_ref_frames {
            // Too many reference pictures in the DPB.
            return false;
        }

        true
    }

    /// `H264Decoder::FinishPicture`: runs the steps after a picture is decoded,
    /// which are the DPB management, the reference marking and the output.
    fn finish_picture(&mut self, pic: H264PictureRef) -> bool {
        // Start by storing the data of the previous picture.
        if pic.borrow().r#ref {
            if !self.reference_picture_marking(&pic) {
                return false;
            }

            let p = pic.borrow();
            self.prev_ref_has_memmgmnt5 = p.mem_mgmt_5;
            self.prev_ref_top_field_order_cnt = p.top_field_order_cnt;
            self.prev_ref_pic_order_cnt_msb = p.pic_order_cnt_msb;
            self.prev_ref_pic_order_cnt_lsb = p.pic_order_cnt_lsb;
            self.prev_ref_field = p.field;
            self.prev_ref_frame_num = p.frame_num;
        }
        {
            let p = pic.borrow();
            self.prev_frame_num = p.frame_num;
            self.prev_has_memmgmnt5 = p.mem_mgmt_5;
            self.prev_frame_num_offset = p.frame_num_offset;
        }

        // Remove the pictures that are unused for reference or for output.
        self.dpb.delete_unused();

        if let Some(recovery_frame_cnt) = self.recovery_frame_cnt {
            // This is the first picture after the recovery point SEI message.
            // Check the count now that max_frame_num is known.
            if recovery_frame_cnt >= self.max_frame_num {
                // Invalid recovery_frame_cnt: it must be below max_frame_num.
                return false;
            }

            // The frame_num of the first frame that should be output (D.2.8).
            self.recovery_frame_num =
                Some((recovery_frame_cnt + pic.borrow().frame_num) % self.max_frame_num);
            self.recovery_frame_cnt = None;
        }

        if pic.borrow().idr && self.recovery_frame_num.is_some() {
            // The pictures after an IDR picture are correct. The pictures before
            // the recovery frame are not output. The DPB is cleared, since the IDR
            // and the later pictures do not refer to the earlier ones.
            self.recovery_frame_num = None;
            self.dpb.clear();
        }

        // Get all the pictures that were not output yet, and add the one just
        // decoded.
        let mut not_outputted = H264PictureVector::new();
        self.dpb
            .get_not_outputted_pics_appending(&mut not_outputted);
        not_outputted.push(Rc::clone(&pic));

        // Sort them in output order.
        not_outputted.sort_by_key(poc_of);

        // Output as many pictures as possible. A picture can be output when the
        // pictures that would remain in the DPB afterwards are at least
        // max_num_reorder_frames. An output picture that is not a reference
        // picture can leave the DPB.
        let mut output_candidate: usize = 0;
        let mut num_remaining = not_outputted.len();
        while num_remaining > self.max_num_reorder_frames
            // An invalid stream can need the DPB space of a picture before
            // max_num_reorder_frames is reached. Output more then. That may
            // change the output order, but it is better than failing.
            || ((self.dpb.is_full()
                && (!pic.borrow().outputted || pic.borrow().r#ref))
                && num_remaining != 0)
        {
            let Some(candidate) = not_outputted.get(output_candidate).cloned() else {
                break;
            };

            let outputs_now = match self.recovery_frame_num {
                None => true,
                // While decoding ahead to reach a recovery point SEI, skip the
                // pictures before it, to avoid outputting corrupted frames.
                Some(recovery_frame_num) => candidate.borrow().frame_num == recovery_frame_num,
            };
            if outputs_now {
                self.recovery_frame_num = None;
                if !self.output_pic(Rc::clone(&candidate)) {
                    return false;
                }
            }

            if !candidate.borrow().r#ref {
                // The current picture is not in the DPB yet, so it is not removed
                // here, even when it has been output.
                if !Rc::ptr_eq(&candidate, &pic) {
                    self.dpb.delete(&candidate);
                }
            }

            output_candidate += 1;
            num_remaining -= 1;
        }

        // If the picture was not output, or it is a reference picture, it is
        // stored in the DPB.
        let (outputted, is_ref) = {
            let p = pic.borrow();
            (p.outputted, p.r#ref)
        };
        if !outputted || is_ref {
            if self.dpb.is_full() {
                // Nothing could be output to free space, so the stream is broken.
                return false;
            }

            self.dpb.store_pic(pic);
        }

        self.secure_handle = 0;

        true
    }

    /// `H264Decoder::UpdateMaxNumReorderFrames`.
    fn update_max_num_reorder_frames(&mut self, sps: &H264Sps) -> bool {
        if sps.vui_parameters_present_flag && sps.bitstream_restriction_flag {
            let Ok(max_num_reorder_frames) = usize::try_from(sps.max_num_reorder_frames) else {
                // C++ checks the conversion and stops the process. The parser
                // keeps the value in range, so this is not reached.
                self.max_num_reorder_frames = 0;
                return false;
            };
            self.max_num_reorder_frames = max_num_reorder_frames;
            if self.max_num_reorder_frames > self.dpb.max_num_pics() {
                // max_num_reorder_frames is larger than MaxDpbFrames.
                self.max_num_reorder_frames = 0;
                return false;
            }
            return true;
        }

        // max_num_reorder_frames is not present, so infer it from the profile and
        // the constraints (see the VUI semantics in the spec).
        self.max_num_reorder_frames = if sps.constraint_set3_flag {
            match i32::from(sps.profile_idc) {
                44 | 86 | 100 | 110 | 122 | 244 => 0,
                _ => self.dpb.max_num_pics(),
            }
        } else {
            self.dpb.max_num_pics()
        };

        true
    }
}

impl H264Decoder {
    /// `H264Decoder::ProcessPPSAndSPS`: checks the PPS and its SPS, and sets up the
    /// picture size, DPB size, profile and colour space. Sets `need_new_buffers`
    /// when the accelerator must allocate new pictures.
    fn process_pps_and_sps(&mut self, pps_id: i32, need_new_buffers: &mut bool) -> bool {
        let Some(pps) = self.params.pps.get(&pps_id).map(|(pps, _)| pps.clone()) else {
            return false;
        };
        let Some(sps) = self
            .params
            .sps
            .get(&pps.seq_parameter_set_id)
            .map(|(sps, _)| sps.clone())
        else {
            return false;
        };

        *need_new_buffers = false;

        if !sps.frame_mbs_only_flag {
            // Interlacing is not supported (frame_mbs_only_flag != 1).
            return false;
        }

        let new_pic_size = sps
            .coded_size()
            .map_or(Size::default(), |s| Size::new(s.width, s.height));
        if new_pic_size.is_empty() {
            // Invalid picture size.
            return false;
        }

        let width_mb = new_pic_size.width() / 16;
        let height_mb = new_pic_size.height() / 16;

        // Check that the values are not too large before multiplying. A zero
        // width in macroblocks has no limit, and is rejected below.
        let Some(max_height_mb) = i32::MAX.checked_div(width_mb) else {
            return false;
        };
        if max_height_mb < height_mb {
            // Picture size is too big.
            return false;
        }

        // Spec A.3.1 and A.3.2. For Baseline, Constrained Baseline and Main, the
        // level is Level 1b when level_idc is 11 and constraint_set3_flag is 1.
        let mut level = sps.level_idc;
        if (i32::from(sps.profile_idc) == profile_idc::BASELINE
            || i32::from(sps.profile_idc) == profile_idc::CONSTRAINED_BASELINE
            || i32::from(sps.profile_idc) == profile_idc::MAIN)
            && level == 11
            && sps.constraint_set3_flag
        {
            level = 9; // Level 1b
        }
        let Ok(max_dpb_mbs) = i32::try_from(level_to_max_dpb_mbs(level)) else {
            return false;
        };
        if max_dpb_mbs == 0 {
            return false;
        }

        // MaxDpbFrames from the level limits (spec). The frame size is not zero,
        // so the division is not by zero, unless the picture is less than 16
        // pixels in a dimension.
        let Some(frame_mbs) = width_mb.checked_mul(height_mb).filter(|&n| n > 0) else {
            return false;
        };
        let max_dpb_frames = (max_dpb_mbs / frame_mbs).min(H264DPB::K_DPB_MAX_SIZE as i32);

        // Set the DPB size to at least the level limit, or what the stream needs.
        let max_dpb_size = max_dpb_frames
            .max(sps.max_num_ref_frames)
            .max(sps.max_dec_frame_buffering);
        // Some non-conforming streams need more frames than the level limit.
        // Allow that, up to the maximum number of reference frames.
        let Ok(max_dpb_size) = usize::try_from(max_dpb_size) else {
            return false;
        };
        if max_dpb_size == 0 || max_dpb_size > H264DPB::K_DPB_MAX_SIZE {
            // Invalid DPB size.
            return false;
        }

        let new_chroma_sampling = sps_chroma_sampling(&sps);
        if new_chroma_sampling != self.chroma_sampling {
            self.chroma_sampling = new_chroma_sampling;
        }

        if self.chroma_sampling != VideoChromaSampling::K420 {
            // Only YUV 4:2:0 is supported.
            return false;
        }

        let Some(new_profile) =
            H264Profile::from_profile_idc(i32::from(sps.profile_idc)).map(to_video_codec_profile)
        else {
            return false;
        };
        let Some(new_bit_depth) =
            parse_bit_depth(sps.bit_depth_luma_minus8, sps.bit_depth_chroma_minus8)
        else {
            return false;
        };
        if !is_valid_bit_depth(new_bit_depth, new_profile) {
            // Invalid bit depth for this profile.
            return false;
        }

        // For H.264, prefer the colour space of the frames to the one of the
        // container.
        let mut new_color_space = VideoColorSpace::default();
        let sps_color = sps_color_space(&sps);
        if sps_color.is_specified() {
            new_color_space = sps_color;
        } else if self.container_color_space.is_specified() {
            new_color_space = self.container_color_space;
        }

        if new_color_space.matrix() == MatrixID::Rgb {
            // Some H.264 streams have a VUI with the GBR matrix, but they are
            // ordinary YUV. H.264 supports only 4:2:0 and BGR is for 4:4:4, so
            // default to Rec709 (crbug.com/341266991).
            assert_ne!(self.chroma_sampling, VideoChromaSampling::K444);
            new_color_space = VideoColorSpace::rec709();
        }

        let is_color_space_change =
            new_color_space.is_specified() && new_color_space != self.picture_color_space;

        if self.pic_size != new_pic_size
            || self.dpb.max_num_pics() != max_dpb_size
            || self.profile != new_profile
            || self.bit_depth != new_bit_depth
            || is_color_space_change
        {
            if !self.flush() {
                return false;
            }
            *need_new_buffers = true;
            self.profile = new_profile;
            self.bit_depth = new_bit_depth;
            self.pic_size = new_pic_size;
            self.picture_color_space = new_color_space;
            self.dpb.set_max_num_pics(max_dpb_size);
        }

        let pic_rect = Rect::from_size(new_pic_size);
        let mut new_visible_rect = sps
            .visible_rect()
            .map_or(pic_rect, |r| Rect::from_xywh(r.x, r.y, r.width, r.height));
        if !pic_rect.contains_rect(&new_visible_rect) {
            // The visible rect is outside the picture, so use the picture size.
            new_visible_rect = pic_rect;
        }
        if self.visible_rect != new_visible_rect {
            self.visible_rect = new_visible_rect;
        }

        if !self.update_max_num_reorder_frames(&sps) {
            return false;
        }

        if *need_new_buffers {
            self.ref_pic_list_p0.clear();
            self.ref_pic_list_b0.clear();
            self.ref_pic_list_b1.clear();
        }
        true
    }

    /// `H264Decoder::FinishPrevFrameIfPresent`: decodes and finishes the picture
    /// that is waiting, if there is one.
    fn finish_prev_frame_if_present(&mut self) -> H264AcceleratorStatus {
        // If a frame is waiting to be decoded, decode it and finish it.
        if self.curr_pic.is_some() {
            let result = self.decode_picture();
            if result != H264AcceleratorStatus::Ok {
                return result;
            }

            if let Some(pic) = self.curr_pic.take() {
                if !self.finish_picture(pic) {
                    return H264AcceleratorStatus::Fail;
                }
            }
        }

        H264AcceleratorStatus::Ok
    }

    /// `H264Decoder::HandleFrameNumGap`: fills a gap in `frame_num` with
    /// "non-existing" pictures (spec 8.2.5.2).
    fn handle_frame_num_gap(&mut self, frame_num: i32) -> bool {
        let Some(gaps_allowed) = self
            .params
            .sps
            .get(&self.curr_sps_id)
            .map(|(sps, _)| sps.gaps_in_frame_num_value_allowed_flag)
        else {
            return false;
        };

        if !gaps_allowed {
            // Youtube's Android app sometimes sends an invalid frame_num after a
            // seek. Ignoring the error works around that, and no artefacts are
            // visible.
            return true;
        }

        // 7.4.3/7-23.
        let max_frame_num = self.max_frame_num;
        let mut unused_short_term_frame_num = (self.prev_ref_frame_num + 1) % max_frame_num;

        let gap_size = (frame_num - unused_short_term_frame_num + max_frame_num) % max_frame_num;
        let dpb_max = H264DPB::K_DPB_MAX_SIZE as i32;
        if gap_size > dpb_max {
            // A gap larger than the DPB inevitably pushes out all the frames. Do
            // not make thousands of dummy pictures: move the state to just before
            // the last K_DPB_MAX_SIZE frames, and the loop below fills the DPB.
            let skip_count = gap_size - dpb_max;

            if let Some(recovery_frame_num) = self.recovery_frame_num {
                let recovery_offset = (recovery_frame_num - unused_short_term_frame_num
                    + max_frame_num)
                    % max_frame_num;
                if recovery_offset < skip_count {
                    // The recovery frame was skipped, so stop dropping frames.
                    self.recovery_frame_num = None;
                }
            }

            if self.prev_has_memmgmnt5 {
                self.prev_frame_num_offset = 0;
                self.prev_has_memmgmnt5 = false;
            }

            let mut wrap_count = 0;
            if self.prev_frame_num > unused_short_term_frame_num {
                wrap_count += 1;
            }
            if unused_short_term_frame_num + skip_count > max_frame_num {
                wrap_count += 1;
            }

            if wrap_count > 0 {
                let Some(offset) = self
                    .prev_frame_num_offset
                    .checked_add(wrap_count * max_frame_num)
                else {
                    // Frame num offset overflow.
                    return false;
                };
                self.prev_frame_num_offset = offset;
            }

            let advanced_frame_num = (unused_short_term_frame_num + skip_count) % max_frame_num;
            self.prev_ref_frame_num = (advanced_frame_num - 1 + max_frame_num) % max_frame_num;
            self.prev_frame_num = self.prev_ref_frame_num;
            self.prev_ref_has_memmgmnt5 = false;

            unused_short_term_frame_num = advanced_frame_num;
        }

        while unused_short_term_frame_num != frame_num {
            let pic = new_pic();
            if !self.init_nonexisting_picture(&pic, unused_short_term_frame_num) {
                return false;
            }

            self.update_pic_nums(unused_short_term_frame_num);

            if !self.finish_picture(pic) {
                return false;
            }

            unused_short_term_frame_num += 1;
            unused_short_term_frame_num %= max_frame_num;
        }

        true
    }

    /// `H264Decoder::StartNewFrame`: starts the frame of the current slice.
    fn start_new_frame(&mut self, slice_hdr: &H264SliceHeader) -> H264AcceleratorStatus {
        // The C++ has a note that max_num_ref_frames is not handled per spec yet.
        assert!(self.curr_pic.is_some(), "StartNewFrame needs a picture");

        self.curr_pps_id = slice_hdr.pic_parameter_set_id;
        let Some(pps) = self
            .params
            .pps
            .get(&self.curr_pps_id)
            .map(|(pps, _)| pps.clone())
        else {
            return H264AcceleratorStatus::Fail;
        };

        self.curr_sps_id = pps.seq_parameter_set_id;
        let Some(sps) = self
            .params
            .sps
            .get(&self.curr_sps_id)
            .map(|(sps, _)| sps.clone())
        else {
            return H264AcceleratorStatus::Fail;
        };

        self.max_frame_num = 1i32.wrapping_shl((sps.log2_max_frame_num_minus4 + 4) as u32);
        let frame_num = slice_hdr.frame_num;
        if slice_hdr.idr_pic_flag {
            self.prev_ref_frame_num = 0;
        }

        // 7.4.3.
        if frame_num != self.prev_ref_frame_num
            && frame_num != (self.prev_ref_frame_num + 1) % self.max_frame_num
            && !self.handle_frame_num_gap(frame_num)
        {
            return H264AcceleratorStatus::Fail;
        }

        if !self.init_curr_picture(slice_hdr) {
            return H264AcceleratorStatus::Fail;
        }

        self.update_pic_nums(frame_num);

        if self.requires_ref_lists {
            self.prepare_ref_pic_lists();
        }

        let Some(pic) = self.curr_pic.clone() else {
            return H264AcceleratorStatus::Fail;
        };
        self.accelerator.submit_frame_metadata(
            &sps,
            &pps,
            &self.dpb,
            &self.ref_pic_list_p0,
            &self.ref_pic_list_b0,
            &self.ref_pic_list_b1,
            pic,
        )
    }

    /// `H264Decoder::IsNewPrimaryCodedPicture` (7.4.1.2.4). Returns true when the
    /// slice starts a new picture.
    pub fn is_new_primary_coded_picture(
        curr_pic: Option<&H264Picture>,
        curr_pps_id: i32,
        sps: Option<&H264Sps>,
        slice_hdr: &H264SliceHeader,
    ) -> bool {
        let Some(curr_pic) = curr_pic else {
            return true;
        };

        // 7.4.1.2.4, assumes non-interlaced. The stream does not carry the
        // full sample encryption flag here: encrypted streams are not supported.
        if slice_hdr.frame_num != curr_pic.frame_num
            || slice_hdr.pic_parameter_set_id != curr_pps_id
            || i32::from(slice_hdr.nal_ref_idc) != curr_pic.nal_ref_idc
            || slice_hdr.idr_pic_flag != curr_pic.idr
            || (slice_hdr.idr_pic_flag
                && (slice_hdr.idr_pic_id != curr_pic.idr_pic_id
                    // If two consecutive IDR slices have first_mb_in_slice == 0, the
                    // second one starts a new picture. Some encoders do not change
                    // idr_pic_id for two consecutive IDRs.
                    || slice_hdr.first_mb_in_slice == 0))
        {
            return true;
        }

        let Some(sps) = sps else {
            return false;
        };

        if sps.pic_order_cnt_type == curr_pic.pic_order_cnt_type {
            if curr_pic.pic_order_cnt_type == 0 {
                if slice_hdr.pic_order_cnt_lsb != curr_pic.pic_order_cnt_lsb
                    || slice_hdr.delta_pic_order_cnt_bottom != curr_pic.delta_pic_order_cnt_bottom
                {
                    return true;
                }
            } else if curr_pic.pic_order_cnt_type == 1
                && (slice_hdr.delta_pic_order_cnt0 != curr_pic.delta_pic_order_cnt0
                    || slice_hdr.delta_pic_order_cnt1 != curr_pic.delta_pic_order_cnt1)
            {
                return true;
            }
        }

        false
    }

    /// `H264Decoder::PreprocessCurrentSlice`: finishes the previous picture when
    /// the slice starts a new one, and handles IDR flushes.
    fn preprocess_current_slice(&mut self) -> H264AcceleratorStatus {
        let Some(slice_hdr) = self.curr_slice_hdr.clone() else {
            return H264AcceleratorStatus::Fail;
        };

        let sps = self
            .params
            .sps
            .get(&self.curr_sps_id)
            .map(|(sps, _)| sps.clone());
        let is_new_picture = {
            let curr = self.curr_pic.clone();
            let curr_ref = curr.as_ref().map(|pic| pic.borrow());
            Self::is_new_primary_coded_picture(
                curr_ref.as_deref(),
                self.curr_pps_id,
                sps.as_ref(),
                &slice_hdr,
            )
        };

        if is_new_picture {
            // A new picture: first finish the previous one.
            let result = self.finish_prev_frame_if_present();
            if result != H264AcceleratorStatus::Ok {
                return result;
            }

            debug_assert!(self.curr_pic.is_none());

            if slice_hdr.first_mb_in_slice != 0 {
                // ASO or an invalid stream.
                return H264AcceleratorStatus::Fail;
            }

            // If the new picture is an IDR, flush the DPB.
            if slice_hdr.idr_pic_flag {
                // Output all the remaining pictures, unless the stream says not to.
                if !slice_hdr.no_output_of_prior_pics_flag && !self.flush() {
                    return H264AcceleratorStatus::Fail;
                }
                self.dpb.clear();
                self.last_output_poc = i32::MIN;
            }
        }

        H264AcceleratorStatus::Ok
    }

    /// `H264Decoder::ProcessCurrentSlice`: submits the current slice to the
    /// accelerator. `nalu_data` is the NAL unit of the slice.
    fn process_current_slice(&mut self, nalu_data: &[u8]) -> H264AcceleratorStatus {
        let Some(slice_hdr) = self.curr_slice_hdr.clone() else {
            return H264AcceleratorStatus::Fail;
        };
        let Some(curr_pic) = self.curr_pic.clone() else {
            return H264AcceleratorStatus::Fail;
        };

        self.max_pic_num = if !slice_hdr.field_pic_flag {
            self.max_frame_num
        } else {
            2 * self.max_frame_num
        };

        let mut ref_pic_list0 = RefPicList::new();
        let mut ref_pic_list1 = RefPicList::new();
        // Encrypted streams, whose full sample encryption skips this step, are not
        // supported, so the lists are always built here.
        if self.requires_ref_lists
            && !self.modify_reference_pic_lists(&slice_hdr, &mut ref_pic_list0, &mut ref_pic_list1)
        {
            return H264AcceleratorStatus::Fail;
        }

        let Some(pps) = self
            .params
            .pps
            .get(&self.curr_pps_id)
            .map(|(pps, _)| pps.clone())
        else {
            return H264AcceleratorStatus::Fail;
        };

        self.accelerator.submit_slice(
            &pps,
            &slice_hdr,
            &ref_pic_list0,
            &ref_pic_list1,
            curr_pic,
            nalu_data,
            &[],
        )
    }

    /// `H264Decoder::FillH264PictureFromSliceHeader`: fills the picture from the
    /// slice header and the SPS. Returns false for an interlaced slice, or when
    /// the SPS is missing.
    pub fn fill_h264_picture_from_slice_header(
        sps: Option<&H264Sps>,
        slice_hdr: &H264SliceHeader,
        pic: &mut H264Picture,
    ) -> bool {
        fill_h264_picture_from_slice_header(sps, slice_hdr, pic)
    }
}

/// `H264Decoder::FillH264PictureFromSliceHeader`. See the associated function.
fn fill_h264_picture_from_slice_header(
    sps: Option<&H264Sps>,
    slice_hdr: &H264SliceHeader,
    pic: &mut H264Picture,
) -> bool {
    pic.idr = slice_hdr.idr_pic_flag;
    if pic.idr {
        pic.idr_pic_id = slice_hdr.idr_pic_id;
    }

    if slice_hdr.field_pic_flag {
        // Interlaced video is not supported.
        return false;
    }
    pic.field = H264PictureField::FieldNone;

    pic.nal_ref_idc = i32::from(slice_hdr.nal_ref_idc);
    pic.r#ref = slice_hdr.nal_ref_idc != 0;
    // This assumes a non-interlaced stream.
    pic.frame_num = slice_hdr.frame_num;
    pic.pic_num = slice_hdr.frame_num;

    let Some(sps) = sps else {
        return false;
    };

    pic.pic_order_cnt_type = sps.pic_order_cnt_type;
    match pic.pic_order_cnt_type {
        0 => {
            pic.pic_order_cnt_lsb = slice_hdr.pic_order_cnt_lsb;
            pic.delta_pic_order_cnt_bottom = slice_hdr.delta_pic_order_cnt_bottom;
        }
        1 => {
            pic.delta_pic_order_cnt0 = slice_hdr.delta_pic_order_cnt0;
            pic.delta_pic_order_cnt1 = slice_hdr.delta_pic_order_cnt1;
        }
        2 => {}
        _ => {
            // C++ NOTREACHED. The parser only gives types 0 to 2.
            return false;
        }
    }
    true
}

impl H264Decoder {
    /// Marks the decoder as failed, as `SET_ERROR_AND_RETURN` does, and returns the
    /// decode error.
    fn error_result(&mut self) -> DecodeResult {
        self.state = State::Error;
        DecodeResult::DecodeError
    }

    /// Records the result of an accelerator call, as `CHECK_ACCELERATOR_RESULT`
    /// does. `TryAgain` is returned as is, so that the step is retried later.
    fn check_status(&mut self, status: H264AcceleratorStatus) -> Result<(), DecodeResult> {
        match status {
            H264AcceleratorStatus::Ok => Ok(()),
            H264AcceleratorStatus::TryAgain => Err(DecodeResult::TryAgain),
            H264AcceleratorStatus::Fail | H264AcceleratorStatus::NotSupported => {
                Err(self.error_result())
            }
        }
    }

    /// The steps of `decode` for a slice NAL unit (the IDR and non-IDR cases of
    /// the C++ switch). Each step that can return `TryAgain` is recorded in
    /// `state`, so the next call resumes at that step.
    fn decode_slice(
        &mut self,
        parser: &mut H264Parser<'_>,
        bytes: &[u8],
        curr: CurrNalu,
    ) -> Result<(), DecodeResult> {
        // The slice header is parsed on the call that reads the NAL unit, so the
        // parser is still positioned in it here.
        if self.curr_slice_hdr.is_none() {
            self.state = State::ParseSliceHeader;
        }

        if self.state == State::ParseSliceHeader {
            let nalu = H264Nalu {
                data: bytes.get(curr.start..curr.end).unwrap_or(&[]),
                nal_ref_idc: curr.nal_ref_idc,
                nal_unit_type: curr.nal_unit_type,
            };
            let header = match parser.parse_slice_header(&nalu) {
                Ok(header) => header,
                Err(_) => return Err(self.error_result()),
            };
            self.curr_slice_hdr = Some(Box::new(header));
            self.state = State::TryPreprocessCurrentSlice;
        }

        if self.state == State::TryPreprocessCurrentSlice {
            let status = self.preprocess_current_slice();
            self.check_status(status)?;
            self.state = State::EnsurePicture;
        }

        if self.state == State::EnsurePicture {
            if self.curr_pic.is_some() {
                // The picture exists, so go on with the slice.
                self.state = State::TryCurrentSlice;
            } else {
                let Some(pps_id) = self.curr_slice_hdr.as_ref().map(|h| h.pic_parameter_set_id)
                else {
                    return Err(self.error_result());
                };
                let mut need_new_buffers = false;
                if !self.process_pps_and_sps(pps_id, &mut need_new_buffers) {
                    return Err(self.error_result());
                }

                if need_new_buffers {
                    // The client must allocate new surfaces. The state is not
                    // advanced, so the next call runs this step again.
                    return Err(DecodeResult::ConfigChange);
                }

                // New picture, or the previous one is finished: try to start one,
                // or tell the client that surfaces are needed.
                let pic = if self.secure_handle != 0 {
                    self.accelerator
                        .create_h264_picture_secure(self.secure_handle)
                } else {
                    self.accelerator.create_h264_picture()
                };
                let Some(pic) = pic else {
                    return Err(DecodeResult::RanOutOfSurfaces);
                };
                pic.borrow_mut().set_dynamic_hdr_metadata(
                    &self.hdr_metadata_bitstream,
                    self.decoder_buffer.as_deref(),
                );
                self.curr_pic = Some(pic);

                self.state = State::TryNewFrame;
            }
        }

        if self.state == State::TryNewFrame {
            let Some(header) = self.curr_slice_hdr.clone() else {
                return Err(self.error_result());
            };
            let status = self.start_new_frame(&header);
            self.check_status(status)?;
            self.state = State::TryCurrentSlice;
        }

        let nalu_data = bytes.get(curr.start..curr.end).unwrap_or(&[]);
        let status = self.process_current_slice(nalu_data);
        self.check_status(status)?;
        self.curr_slice_hdr = None;
        self.state = State::Decoding;
        Ok(())
    }

    /// The body of the `decode` loop for one NAL unit. `bytes` is the stream the
    /// NAL unit is in.
    fn decode_nalu(
        &mut self,
        parser: &mut H264Parser<'_>,
        bytes: &[u8],
        curr: CurrNalu,
    ) -> Result<(), DecodeResult> {
        let nalu_data = bytes.get(curr.start..curr.end).unwrap_or(&[]);
        // The NAL unit with the start code in front, as the parameter sets are
        // stored for the next call.
        let stored_nalu = || {
            let mut stored = vec![0, 0, 0, 1];
            stored.extend_from_slice(nalu_data);
            stored
        };

        match curr.nal_unit_type {
            nal_unit_type::NON_IDR_SLICE | nal_unit_type::IDR_SLICE => {
                // A non-IDR slice cannot be resumed from, except after a recovery
                // point SEI, which the state tells us about.
                if curr.nal_unit_type == nal_unit_type::NON_IDR_SLICE
                    && (self.state == State::Error
                        || (self.state == State::AfterReset && self.recovery_frame_cnt.is_none()))
                {
                    return Ok(());
                }

                // An SPS is needed first. Skip this slice and keep looking.
                if self.state == State::NeedStreamMetadata {
                    return Ok(());
                }

                self.decode_slice(parser, bytes, curr)
            }
            nal_unit_type::SPS => {
                let status = self.finish_prev_frame_if_present();
                self.check_status(status)?;
                let sps_id = match parser.parse_sps() {
                    Ok(sps_id) => sps_id,
                    Err(_) => return Err(self.error_result()),
                };
                let Some(sps) = parser.sps(sps_id).cloned() else {
                    return Err(self.error_result());
                };
                self.params.insert_sps(sps_id, sps.clone(), stored_nalu());
                self.accelerator.process_sps(&sps, nalu_data);

                if self.state == State::NeedStreamMetadata {
                    self.state = State::AfterReset;
                }
                Ok(())
            }
            nal_unit_type::PPS => {
                let status = self.finish_prev_frame_if_present();
                self.check_status(status)?;
                let pps_id = match parser.parse_pps() {
                    Ok(pps_id) => pps_id,
                    Err(_) => return Err(self.error_result()),
                };
                self.last_parsed_pps_id = pps_id;
                let Some(pps) = parser.pps(pps_id).cloned() else {
                    return Err(self.error_result());
                };
                self.params.insert_pps(pps_id, pps.clone(), stored_nalu());
                self.accelerator.process_pps(&pps, nalu_data);
                Ok(())
            }
            nal_unit_type::AUD | nal_unit_type::EOSEQ | nal_unit_type::EOSTREAM => {
                if self.state != State::Decoding {
                    return Ok(());
                }
                let status = self.finish_prev_frame_if_present();
                self.check_status(status)
            }
            nal_unit_type::SEI_MESSAGE => {
                // A broken SEI message is skipped, as in C++.
                let Ok(messages) = parser.parse_sei() else {
                    return Ok(());
                };
                for message in messages {
                    match message {
                        H264SeiMessage::RecoveryPoint(recovery_point) => {
                            // After a reset, a recovery point SEI can start the
                            // decoding. A recovery point that is already being
                            // handled is skipped.
                            if self.state == State::AfterReset
                                && self.recovery_frame_cnt.is_none()
                                && self.recovery_frame_num.is_none()
                            {
                                self.recovery_frame_cnt = Some(recovery_point.recovery_frame_cnt);
                                if recovery_point.recovery_frame_cnt < 0 {
                                    // The count must not be less than 0.
                                    return Err(self.error_result());
                                }
                            }
                        }
                        H264SeiMessage::ContentLightLevelInfo(info) => {
                            let clli = H26xSEIContentLightLevelInfo {
                                max_content_light_level: info.max_content_light_level,
                                max_picture_average_light_level: info
                                    .max_picture_average_light_level,
                            };
                            self.hdr_metadata_bitstream.set_clli(clli.to_sk_hdr());
                        }
                        H264SeiMessage::MasteringDisplayInfo(info) => {
                            let mdcv = H26xSEIMasteringDisplayInfo {
                                display_primaries: info.display_primaries,
                                white_points: info.white_points,
                                max_luminance: info.max_luminance,
                                min_luminance: info.min_luminance,
                            };
                            self.hdr_metadata_bitstream.set_mdcv(mdcv.to_sk_hdr());
                        }
                        // The AGTM of the user data T.35 SEI needs an SkHdrAgtmParser,
                        // which the decoder has no way to get. See the module docs.
                        H264SeiMessage::UserDataRegisteredT35(_) => {}
                    }
                }
                Ok(())
            }
            _ => {
                // Other NAL unit types are skipped.
                Ok(())
            }
        }
    }
}

impl AcceleratedVideoDecoder for H264Decoder {
    /// `H264Decoder::SetStream`. Encrypted buffers are not supported: the
    /// parser of the C++ takes the subsamples, which this crate does not port. The
    /// decoder goes to the error state for them.
    fn set_stream(&mut self, id: i32, decoder_buffer: Rc<DecoderBuffer>) {
        self.curr_nalu = None;
        self.curr_slice_hdr = None;

        let encrypted = decoder_buffer.decrypt_config().is_some();
        self.secure_handle = decoder_buffer
            .side_data()
            .map_or(0, |side_data| side_data.secure_handle);
        self.decoder_buffer = Some(decoder_buffer);

        self.stream_id = id;
        self.decoder_buffer_has_been_changed = true;
        self.stream_pos = 0;
        if encrypted {
            self.state = State::Error;
        }
    }

    /// `H264Decoder::Flush`.
    fn flush(&mut self) -> bool {
        H264Decoder::flush(self)
    }

    /// `H264Decoder::Reset`.
    fn reset(&mut self) {
        H264Decoder::reset(self);
    }

    /// `H264Decoder::Decode`.
    ///
    /// Not ported in full: the encrypted slice headers (CENCv1) and the AGTM from
    /// the user data T.35 SEI message are missing. See the module docs.
    fn decode(&mut self) -> DecodeResult {
        if self.state == State::Error {
            // Decoder in error state.
            return DecodeResult::DecodeError;
        }

        // The buffer and the replayed parameter sets are locals, so that the
        // parser can borrow them while `self` changes.
        let buffer = self.decoder_buffer.clone();
        let bytes: &[u8] = match buffer.as_deref() {
            Some(buffer) => buffer.first(buffer.size()),
            None => &[],
        };

        if self.decoder_buffer_has_been_changed {
            // The accelerator is told here, not in set_stream, in case it needs
            // TryAgain.
            match self.accelerator.set_stream(bytes, None) {
                H264AcceleratorStatus::Ok | H264AcceleratorStatus::NotSupported => {}
                H264AcceleratorStatus::TryAgain => return DecodeResult::TryAgain,
                H264AcceleratorStatus::Fail => return self.error_result(),
            }

            // Only call this again on the next set_stream.
            self.decoder_buffer_has_been_changed = false;
        }

        let (replay_sps, replay_pps) = self.params.replay_bytes();
        let mut parser = H264Parser::new();
        replay_param_sets(&mut parser, &replay_sps, &replay_pps);
        parser.set_stream(bytes.get(self.stream_pos..).unwrap_or(&[]));

        loop {
            if self.curr_nalu.is_none() {
                match parser.advance_to_next_nalu() {
                    Ok(nalu) => {
                        let Some(start) = offset_in(bytes, nalu.data) else {
                            return self.error_result();
                        };
                        // The parser's stream continues where this NAL unit ends.
                        let end = start + nalu.data.len();
                        self.stream_pos = end;
                        self.curr_nalu = Some(CurrNalu {
                            start,
                            end,
                            nal_ref_idc: nalu.nal_ref_idc,
                            nal_unit_type: nalu.nal_unit_type,
                        });
                    }
                    Err(H264Error::EndOfStream) => {
                        self.stream_pos = bytes.len();
                        let status = self.finish_prev_frame_if_present();
                        if let Err(result) = self.check_status(status) {
                            return result;
                        }
                        return DecodeResult::RanOutOfStreamData;
                    }
                    Err(_) => return self.error_result(),
                }
            }

            let Some(curr) = self.curr_nalu else {
                return self.error_result();
            };
            if let Err(result) = self.decode_nalu(&mut parser, bytes, curr) {
                return result;
            }
            self.curr_nalu = None;
        }
    }

    fn get_pic_size(&self) -> Size {
        self.pic_size
    }

    fn get_visible_rect(&self) -> Rect {
        self.visible_rect
    }

    fn get_profile(&self) -> VideoCodecProfile {
        self.profile
    }

    fn get_bit_depth(&self) -> u8 {
        self.bit_depth
    }

    fn get_chroma_sampling(&self) -> VideoChromaSampling {
        self.chroma_sampling
    }

    fn get_video_color_space(&self) -> VideoColorSpace {
        self.picture_color_space
    }

    fn get_required_num_of_pictures(&self) -> usize {
        // Pictures in the pipeline, besides the reference pictures.
        let pics_in_pipeline = limits::MAX_VIDEO_FRAMES as usize + 1;
        self.get_num_reference_frames() + pics_in_pipeline
    }

    fn get_num_reference_frames(&self) -> usize {
        // The maximum number of pictures in the DPB.
        self.dpb.max_num_pics()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An accelerator that accepts every call and makes pictures on demand.
    struct NullAccelerator;

    impl H264Accelerator for NullAccelerator {
        fn create_h264_picture(&mut self) -> Option<H264PictureRef> {
            Some(new_pic())
        }

        fn submit_frame_metadata(
            &mut self,
            _sps: &H264Sps,
            _pps: &H264Pps,
            _dpb: &H264DPB,
            _ref_pic_list_p0: &[Option<H264PictureRef>],
            _ref_pic_list_b0: &[Option<H264PictureRef>],
            _ref_pic_list_b1: &[Option<H264PictureRef>],
            _pic: H264PictureRef,
        ) -> H264AcceleratorStatus {
            H264AcceleratorStatus::Ok
        }

        fn submit_slice(
            &mut self,
            _pps: &H264Pps,
            _slice_hdr: &H264SliceHeader,
            _ref_pic_list0: &[Option<H264PictureRef>],
            _ref_pic_list1: &[Option<H264PictureRef>],
            _pic: H264PictureRef,
            _data: &[u8],
            _subsamples: &[SubsampleEntry],
        ) -> H264AcceleratorStatus {
            H264AcceleratorStatus::Ok
        }

        fn submit_decode(&mut self, _pic: H264PictureRef) -> H264AcceleratorStatus {
            H264AcceleratorStatus::Ok
        }

        fn output_picture(&mut self, _pic: H264PictureRef) -> bool {
            true
        }

        fn reset(&mut self) {}
    }

    fn test_decoder() -> H264Decoder {
        H264Decoder::new(
            Box::new(NullAccelerator),
            VideoCodecProfile::Unknown,
            VideoColorSpace::default(),
        )
    }

    fn pic_with(pic_num: i32, long_term: bool) -> H264PictureRef {
        let mut pic = H264Picture::default();
        pic.pic_num = pic_num;
        pic.long_term_pic_num = pic_num;
        pic.long_term = long_term;
        pic.r#ref = true;
        Rc::new(RefCell::new(pic))
    }

    #[test]
    fn parse_bit_depth_accepts_equal_depths_only() {
        assert_eq!(parse_bit_depth(0, 0), Some(8));
        assert_eq!(parse_bit_depth(2, 2), Some(10));
        assert_eq!(parse_bit_depth(4, 4), Some(12));
        assert_eq!(parse_bit_depth(6, 6), Some(14));
        // Luma and chroma with different depths are not supported.
        assert_eq!(parse_bit_depth(0, 2), None);
    }

    #[test]
    fn is_valid_bit_depth_follows_the_profile() {
        assert!(is_valid_bit_depth(8, VideoCodecProfile::H264Main));
        assert!(!is_valid_bit_depth(10, VideoCodecProfile::H264Main));
        assert!(is_valid_bit_depth(10, VideoCodecProfile::H264High10));
        assert!(!is_valid_bit_depth(12, VideoCodecProfile::H264High10));
        assert!(is_valid_bit_depth(
            14,
            VideoCodecProfile::H264High444Predictive
        ));
        assert!(!is_valid_bit_depth(14, VideoCodecProfile::H264StereoHigh));
    }

    #[test]
    fn shift_right_and_insert_moves_entries_and_grows_list() {
        let mut list: RefPicList = vec![Some(pic_with(1, false)), None];
        let new_pic = pic_with(9, false);
        shift_right_and_insert(&mut list, 0, 1, Rc::clone(&new_pic));
        // The list has to + 2 entries: the old entries move one place right.
        assert_eq!(list.len(), 3);
        assert!(Rc::ptr_eq(list[0].as_ref().unwrap(), &new_pic));
        assert_eq!(list[1].as_ref().map(pic_num_of), Some(1));
        assert!(list[2].is_none());
    }

    #[test]
    fn modify_reference_pic_list_without_flag_only_resizes() {
        let decoder = test_decoder();
        let mut hdr = H264SliceHeader {
            num_ref_idx_l0_active_minus1: 2,
            ..Default::default()
        };
        let mut list: RefPicList = vec![Some(pic_with(3, false))];
        assert!(decoder.modify_reference_pic_list(&hdr, 0, &mut list));
        assert_eq!(list.len(), 3);
        assert!(list[0].is_some());
        assert!(list[1].is_none() && list[2].is_none());

        // A negative count is rejected.
        hdr.num_ref_idx_l0_active_minus1 = -1;
        assert!(!decoder.modify_reference_pic_list(&hdr, 0, &mut list));
    }

    #[test]
    fn is_new_primary_coded_picture_without_picture_is_true() {
        let hdr = H264SliceHeader::default();
        assert!(H264Decoder::is_new_primary_coded_picture(
            None, 0, None, &hdr
        ));
    }

    #[test]
    fn is_new_primary_coded_picture_compares_frame_num() {
        let mut curr = H264Picture::default();
        curr.frame_num = 4;
        let mut hdr = H264SliceHeader {
            frame_num: 5,
            ..Default::default()
        };
        assert!(H264Decoder::is_new_primary_coded_picture(
            Some(&curr),
            0,
            None,
            &hdr
        ));
        // The same frame_num with no SPS: the picture is not new.
        hdr.frame_num = 4;
        assert!(!H264Decoder::is_new_primary_coded_picture(
            Some(&curr),
            0,
            None,
            &hdr
        ));
    }

    #[test]
    fn fill_picture_rejects_interlaced_and_missing_sps() {
        let mut pic = H264Picture::default();
        let hdr = H264SliceHeader {
            field_pic_flag: true,
            ..Default::default()
        };
        assert!(!H264Decoder::fill_h264_picture_from_slice_header(
            None, &hdr, &mut pic
        ));
        let progressive = H264SliceHeader {
            frame_num: 7,
            nal_ref_idc: 2,
            ..Default::default()
        };
        // Without an SPS the picture is filled in part and reports the error.
        assert!(!H264Decoder::fill_h264_picture_from_slice_header(
            None,
            &progressive,
            &mut pic
        ));
        assert_eq!(pic.frame_num, 7);
        assert!(pic.r#ref);
    }

    #[test]
    fn new_decoder_reports_its_defaults() {
        let decoder = test_decoder();
        assert_eq!(decoder.get_bit_depth(), 0);
        assert_eq!(decoder.get_chroma_sampling(), VideoChromaSampling::Unknown);
        assert_eq!(decoder.get_num_reference_frames(), 0);
        assert_eq!(decoder.get_required_num_of_pictures(), 5);
    }

    #[test]
    fn decode_without_stream_runs_out_of_stream_data() {
        let mut decoder = test_decoder();
        assert_eq!(decoder.decode(), DecodeResult::RanOutOfStreamData);
    }

    #[test]
    fn to_video_codec_profile_maps_each_profile() {
        assert_eq!(
            to_video_codec_profile(H264Profile::High),
            VideoCodecProfile::H264High
        );
        assert_eq!(
            to_video_codec_profile(H264Profile::Baseline),
            VideoCodecProfile::H264Baseline
        );
    }
}
