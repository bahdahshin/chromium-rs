// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/av1_decoder.h` and `media/gpu/av1_decoder.cc`: the AV1
//! decoder that parses an OBU stream and hands each frame to an
//! [`AV1Accelerator`].
//!
//! The C++ decoder drives libgav1 (`ObuParser`, `DecoderState` and
//! `BufferPool`). libgav1 is not ported. The decoder takes the part it uses as
//! the traits [`Libgav1Backend`], [`Libgav1Parser`] and [`Libgav1DecoderState`],
//! and the plain data types [`ObuSequenceHeader`], [`ObuFrameHeader`],
//! [`ObuMetadata`], [`ObuHeader`] and [`TileBuffer`] hold what it reads.

use std::rc::Rc;

use chromium_mojom::skia::public::mojom::hdr_metadata::{
    SkHdrContentLightLevelInformation, SkHdrMasteringDisplayColorVolume,
};
use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;
use media_base_s1::agtm::set_agtm_from_t35_with_country_code;
use media_base_s1::limits::{MAX_CANVAS, MAX_DIMENSION, MAX_VIDEO_FRAMES};
use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decrypt_config::DecryptConfig;
use media_gpu_s1::accelerated_video_decoder::{AcceleratedVideoDecoder, DecodeResult};
use media_gpu_s1::av1_picture::{AV1Picture, AV1PictureRef};
use media_gpu_s1::libgav1::{
    BitstreamProfile, FrameType, Libgav1ObuMetadataHdrCll, Libgav1ObuMetadataHdrMdcv,
    LIBGAV1_COLOR_RANGE_STUDIO,
};
use media_parsers_s1::av1_svc_utils::{
    has_av1_spatial_layer_obu, is_av1_spatial_layer_sequence, parse_one_av1_frame, Av1ObuHeader,
    Av1ObuParser, Av1SequenceHeader, Av1StatusCode,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::color_space::RangeID;
use ui_gfx_s5::hdr_metadata::{HdrMetadata, SkHdrAgtmParser};

/// `libgav1::kNumReferenceFrameTypes`. The libgav1 headers are not in the
/// source tree, so this is the AV1 spec value (`NUM_REF_FRAMES`).
pub const NUM_REFERENCE_FRAME_TYPES: usize = 8;

/// `libgav1::kNumInterReferenceFrameTypes`: the length of
/// [`ObuFrameHeader::reference_frame_index`]. The AV1 spec value
/// (`REFS_PER_FRAME`), as the libgav1 headers are not in the source tree.
pub const NUM_INTER_REFERENCE_FRAME_TYPES: usize = 7;

/// The operating point that is always selected (Spec 6.4.1).
const DEFAULT_OPERATING_POINT: u32 = 0;

/// The `ReferenceFrame` of the decoder: the pictures of the 8 reference slots,
/// `AV1ReferenceFrameVector` in C++.
pub type AV1ReferenceFrameVector =
    [Option<AV1PictureRef<ObuFrameHeader>>; NUM_REFERENCE_FRAME_TYPES];

/// The film grain parameters of a frame. Only `apply_grain` is read here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilmGrainParams {
    /// `film_grain_params.apply_grain`.
    pub apply_grain: bool,
}

/// The fields of libgav1's `ObuFrameHeader` that the decoder reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObuFrameHeader {
    pub show_existing_frame: bool,
    pub frame_to_show: i32,
    pub frame_type: FrameType,
    pub show_frame: bool,
    pub refresh_frame_flags: u8,
    pub reference_frame_index: [i8; NUM_INTER_REFERENCE_FRAME_TYPES],
    pub width: i32,
    pub height: i32,
    pub upscaled_width: i32,
    pub render_width: i32,
    pub render_height: i32,
    pub film_grain_params: FilmGrainParams,
}

/// `libgav1::ColorConfig`, as far as the decoder reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColorConfig {
    pub bitdepth: i32,
    pub subsampling_x: i8,
    pub subsampling_y: i8,
    pub is_monochrome: bool,
    pub color_primary: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
    pub color_range: u8,
}

/// `libgav1::kMaxOperatingPoints`, the AV1 spec value (`MAX_NUM_OPERATING_POINTS`).
pub const MAX_OPERATING_POINTS: usize = 32;

/// The fields of libgav1's `ObuSequenceHeader` that the decoder reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObuSequenceHeader {
    pub profile: BitstreamProfile,
    pub color_config: ColorConfig,
    /// `operating_points`.
    pub operating_points: i32,
    /// `operating_point_idc`, one entry per operating point.
    pub operating_point_idc: [i32; MAX_OPERATING_POINTS],
    /// `level`, as (`major`, `minor`) per operating point.
    pub level: [(i32, i32); MAX_OPERATING_POINTS],
    pub max_frame_width: i32,
    pub max_frame_height: i32,
    pub use_128x128_superblock: bool,
    pub film_grain_params_present: bool,
    pub enable_filter_intra: bool,
    pub enable_intra_edge_filter: bool,
    pub enable_interintra_compound: bool,
    pub enable_masked_compound: bool,
    pub enable_warped_motion: bool,
    pub enable_dual_filter: bool,
    pub enable_order_hint: bool,
    pub enable_jnt_comp: bool,
    pub enable_ref_frame_mvs: bool,
    pub enable_superres: bool,
    pub enable_cdef: bool,
    pub enable_restoration: bool,
    pub order_hint_bits: u8,
}

/// `libgav1::ObuHeader`, as far as the decoder reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObuHeader {
    pub has_extension: bool,
    pub spatial_id: i32,
    pub temporal_id: i32,
}

/// `libgav1::TileBuffer`. The decoder only passes these on, and checks that
/// the list is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TileBuffer {
    /// The offset of the tile data in the stream.
    pub data_offset: usize,
    /// The size of the tile data in bytes.
    pub size: usize,
}

/// One `ObuMetadata::itut_t35` entry: the country code and the payload that
/// follows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItuTT35 {
    pub country_code: u8,
    pub payload: Vec<u8>,
}

/// The fields of libgav1's `ObuMetadata` that the decoder reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObuMetadata {
    pub hdr_cll_set: bool,
    pub hdr_cll: Libgav1ObuMetadataHdrCll,
    pub hdr_mdcv_set: bool,
    pub hdr_mdcv: Libgav1ObuMetadataHdrMdcv,
    pub itut_t35: Vec<ItuTT35>,
}

/// A frame buffer of libgav1, `RefCountedBufferPtr` in C++.
pub trait Libgav1Frame: Clone {
    /// `RefCountedBuffer::frame_type()`.
    fn frame_type(&self) -> FrameType;
}

/// The part of libgav1's `ObuParser` that the decoder uses.
pub trait Libgav1Parser {
    /// The frame buffer that the parser fills in.
    type Frame: Libgav1Frame;

    /// `ObuParser::HasData()`.
    fn has_data(&self) -> bool;

    /// `ObuParser::ParseOneFrame()`, which sets `current_frame` to the frame
    /// it parsed. The status is `kStatusOk` or an error.
    fn parse_one_frame(&mut self, current_frame: &mut Option<Self::Frame>) -> Av1StatusCode;

    /// `ObuParser::sequence_header()`.
    fn sequence_header(&self) -> &ObuSequenceHeader;

    /// `ObuParser::set_sequence_header()`.
    fn set_sequence_header(&mut self, sequence_header: ObuSequenceHeader);

    /// `ObuParser::sequence_header_changed()`.
    fn sequence_header_changed(&self) -> bool;

    /// `ObuParser::frame_header()`.
    fn frame_header(&self) -> &ObuFrameHeader;

    /// `ObuParser::obu_headers()`: the headers of the OBUs that
    /// `parse_one_frame` read.
    fn obu_headers(&self) -> &[ObuHeader];

    /// `ObuParser::tile_buffers()`.
    fn tile_buffers(&self) -> &[TileBuffer];

    /// `ObuParser::metadata()`, or `None` when the stream has no metadata.
    fn metadata(&self) -> Option<&ObuMetadata>;
}

/// The part of libgav1's `DecoderState` that the decoder uses.
pub trait Libgav1DecoderState {
    /// The frame buffer that the state keeps.
    type Frame: Libgav1Frame;

    /// True if `reference_frame[index]` is not null.
    fn reference_frame_is_set(&self, index: usize) -> bool;

    /// `DecoderState::UpdateReferenceFrames(current_frame, refresh_frame_flags)`.
    fn update_reference_frames(
        &mut self,
        current_frame: Option<Self::Frame>,
        refresh_frame_flags: i32,
    );
}

/// The libgav1 objects that the decoder creates. The backend owns the
/// `BufferPool`: [`Libgav1Backend::new_state`] makes a new pool with the new
/// state, as `AV1Decoder::Reset` does in C++.
pub trait Libgav1Backend {
    /// `DecoderState`, which also keeps the reference frames.
    type State: Libgav1DecoderState;
    /// `ObuParser`. It shares the state and the pool with the decoder.
    type Parser: Libgav1Parser<Frame = <Self::State as Libgav1DecoderState>::Frame>;

    /// `std::make_unique<libgav1::DecoderState>()` with a new `BufferPool`.
    fn new_state(&mut self) -> Self::State;

    /// `new (std::nothrow) libgav1::ObuParser(data, size, operating_point, pool,
    /// state)`. Returns `None` when the parser cannot be made.
    fn new_parser(&mut self, data: &[u8], operating_point: u32) -> Option<Self::Parser>;
}

/// `AV1Decoder::AV1Accelerator::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AV1AcceleratorStatus {
    /// Operation completed successfully.
    Ok,
    /// Operation failed.
    Fail,
    /// Operation failed because some external data is missing. Retry the same
    /// operation later, once the data has been provided.
    TryAgain,
}

/// `AV1Decoder::AV1Accelerator`: the decoder calls it for the final steps of
/// decoding.
pub trait AV1Accelerator {
    /// Creates a picture for the decoder to store the information of a frame.
    /// May return `None` when no picture is available.
    fn create_av1_picture(&mut self, apply_grain: bool) -> Option<AV1PictureRef<ObuFrameHeader>>;

    /// Creates a picture for secure decoding. Returns `None` by default.
    fn create_av1_picture_secure(
        &mut self,
        _apply_grain: bool,
        _secure_handle: u64,
    ) -> Option<AV1PictureRef<ObuFrameHeader>> {
        None
    }

    /// Submits `pic` to the driver for accelerated decoding.
    fn submit_decode(
        &mut self,
        pic: &AV1Picture<ObuFrameHeader>,
        sequence_header: &ObuSequenceHeader,
        ref_frames: &AV1ReferenceFrameVector,
        tile_buffers: &[TileBuffer],
        data: &[u8],
    ) -> AV1AcceleratorStatus;

    /// Schedules the output of `pic`. Returns false on failure.
    fn output_picture(&mut self, pic: &AV1Picture<ObuFrameHeader>) -> bool;

    /// Notified of each new stream. Returns `Ok` by default.
    fn set_stream(
        &mut self,
        _stream: &[u8],
        _decrypt_config: Option<&DecryptConfig>,
    ) -> AV1AcceleratorStatus {
        AV1AcceleratorStatus::Ok
    }

    /// True if the accelerator can decode operating points with more than one
    /// spatial layer. False by default.
    fn supports_spatial_layers(&self) -> bool {
        false
    }
}

/// The result of one step of `DecodeInternal`'s loop body. `keep_frame` is
/// true where the C++ calls `absl::Cleanup::Cancel()` before returning.
enum Step {
    Next,
    Return {
        result: DecodeResult,
        keep_frame: bool,
    },
}

/// `AV1Decoder`.
pub struct AV1Decoder<B: Libgav1Backend> {
    on_error: bool,
    decoder_buffer: Option<Rc<DecoderBuffer>>,
    // The state is declared before the backend that owns its buffer pool.
    state: B::State,
    parser: Option<B::Parser>,
    backend: B,
    accelerator: Box<dyn AV1Accelerator>,
    ref_frames: AV1ReferenceFrameVector,
    need_sequence_header: bool,
    current_sequence_header: Option<ObuSequenceHeader>,
    current_frame_header: Option<ObuFrameHeader>,
    current_frame: Option<<B::State as Libgav1DecoderState>::Frame>,
    visible_rect: Rect,
    frame_size: Size,
    profile: VideoCodecProfile,
    container_color_space: VideoColorSpace,
    picture_color_space: VideoColorSpace,
    bit_depth: u8,
    chroma_sampling: VideoChromaSampling,
    hdr_metadata_bitstream: HdrMetadata,
    stream_id: i32,
    decrypt_config: Option<Box<DecryptConfig>>,
    secure_handle: u64,
    pending_pic: Option<AV1PictureRef<ObuFrameHeader>>,
    spatial_layer_output_pic: Option<AV1PictureRef<ObuFrameHeader>>,
    spatial_layer_output_pic_spatial_id: i32,
    temporal_unit_spatial_id: Option<i32>,
    agtm_parser: Box<dyn SkHdrAgtmParser>,
    parse_old_syntax: bool,
}

impl<B: Libgav1Backend> AV1Decoder<B> {
    /// `AV1Decoder::AV1Decoder`. `agtm_parser` and `parse_old_syntax` are used
    /// to read the AGTM metadata of the stream; `parse_old_syntax` is the state
    /// of the `kHdrAgtmParseOldSyntax` feature.
    pub fn new(
        mut backend: B,
        accelerator: Box<dyn AV1Accelerator>,
        profile: VideoCodecProfile,
        container_color_space: VideoColorSpace,
        agtm_parser: Box<dyn SkHdrAgtmParser>,
        parse_old_syntax: bool,
    ) -> Self {
        let state = backend.new_state();
        Self {
            on_error: false,
            decoder_buffer: None,
            state,
            parser: None,
            backend,
            accelerator,
            ref_frames: std::array::from_fn(|_| None),
            need_sequence_header: true,
            current_sequence_header: None,
            current_frame_header: None,
            current_frame: None,
            visible_rect: Rect::default(),
            frame_size: Size::default(),
            profile,
            container_color_space,
            picture_color_space: VideoColorSpace::default(),
            bit_depth: 0,
            chroma_sampling: VideoChromaSampling::Unknown,
            hdr_metadata_bitstream: HdrMetadata::default(),
            stream_id: 0,
            decrypt_config: None,
            secure_handle: 0,
            pending_pic: None,
            spatial_layer_output_pic: None,
            spatial_layer_output_pic_spatial_id: 0,
            temporal_unit_spatial_id: None,
            agtm_parser,
            parse_old_syntax,
        }
    }

    /// `ClearCurrentFrame`.
    fn clear_current_frame(&mut self) {
        self.current_frame = None;
        self.current_frame_header = None;
        self.pending_pic = None;
    }

    /// `ClearReferenceFrames`.
    fn clear_reference_frames(&mut self) {
        self.ref_frames = std::array::from_fn(|_| None);
        self.spatial_layer_output_pic = None;
        debug_assert!(
            (0..NUM_REFERENCE_FRAME_TYPES).all(|i| !self.state.reference_frame_is_set(i)),
            "the decoder cleared its reference frames but the parser kept some"
        );
    }

    /// `UpdateReferenceFrames`.
    fn update_reference_frames(&mut self, pic: AV1PictureRef<ObuFrameHeader>) {
        let Some(refresh_frame_flags) = self
            .current_frame_header
            .as_ref()
            .map(|header| header.refresh_frame_flags)
        else {
            return;
        };
        for i in 0..NUM_REFERENCE_FRAME_TYPES {
            if (refresh_frame_flags >> i) & 1 != 0 {
                self.ref_frames[i] = Some(pic.clone());
            }
        }
        self.state
            .update_reference_frames(self.current_frame.clone(), i32::from(refresh_frame_flags));
    }

    /// `CheckAndCleanUpReferenceFrames`. A failed CHECK of C++ returns false
    /// here, so the caller reports a decode error.
    fn check_and_clean_up_reference_frames(&mut self) -> bool {
        for i in 0..NUM_REFERENCE_FRAME_TYPES {
            let parser_has_frame = self.state.reference_frame_is_set(i);
            if parser_has_frame && self.ref_frames[i].is_none() {
                return false;
            }
            if !parser_has_frame && self.ref_frames[i].is_some() {
                self.ref_frames[i] = None;
            }
        }

        // For non-intra frames, every reference frame that the frame header
        // names must be in `ref_frames`.
        let Some(header) = self.current_frame_header.as_ref() else {
            return true;
        };
        if !is_intra_frame(header.frame_type) {
            for &ref_frame_index in &header.reference_frame_index {
                let Ok(index) = usize::try_from(ref_frame_index) else {
                    return false;
                };
                if index >= NUM_REFERENCE_FRAME_TYPES || self.ref_frames[index].is_none() {
                    return false;
                }
            }
        }
        true
    }

    /// `OutputOrHoldPicture`.
    fn output_or_hold_picture(&mut self, pic: AV1PictureRef<ObuFrameHeader>) -> bool {
        if !self.accelerator.supports_spatial_layers() {
            let p = pic.borrow();
            return self.accelerator.output_picture(&p);
        }
        // Only the last shown picture of the DecoderBuffer is output, once the
        // whole buffer is decoded.
        let spatial_id = self
            .parser
            .as_ref()
            .map_or(0, |parser| frame_spatial_id(parser.obu_headers()));
        if self.spatial_layer_output_pic.is_some()
            && spatial_id <= self.spatial_layer_output_pic_spatial_id
        {
            // A second shown frame in the same spatial layer is a malformed
            // temporal unit.
            return false;
        }
        self.spatial_layer_output_pic = Some(pic);
        self.spatial_layer_output_pic_spatial_id = spatial_id;
        true
    }

    /// `DecodeAndOutputPicture`.
    fn decode_and_output_picture(
        &mut self,
        pic: AV1PictureRef<ObuFrameHeader>,
        tile_buffers: &[TileBuffer],
    ) -> AV1AcceleratorStatus {
        let Some(sequence_header) = self.current_sequence_header.clone() else {
            return AV1AcceleratorStatus::Fail;
        };
        let Some(buffer) = self.decoder_buffer.clone() else {
            return AV1AcceleratorStatus::Fail;
        };
        if !self.check_and_clean_up_reference_frames() {
            return AV1AcceleratorStatus::Fail;
        }
        let status = {
            let p = pic.borrow();
            self.accelerator.submit_decode(
                &p,
                &sequence_header,
                &self.ref_frames,
                tile_buffers,
                buffer.first(buffer.size()),
            )
        };
        if status != AV1AcceleratorStatus::Ok {
            if status == AV1AcceleratorStatus::TryAgain {
                self.pending_pic = Some(pic);
            }
            return status;
        }

        let show_frame = pic.borrow().frame_header.show_frame;
        if show_frame && !self.output_or_hold_picture(pic.clone()) {
            return AV1AcceleratorStatus::Fail;
        }
        self.update_reference_frames(pic);
        AV1AcceleratorStatus::Ok
    }

    /// The body of the loop of `DecodeInternal`. The current frame is kept
    /// after the steps that return `keep_frame`.
    fn decode_step(&mut self) -> Step {
        if let Some(pic) = self.pending_pic.take() {
            let tile_buffers = self.tile_buffers_vec();
            return match self.decode_and_output_picture(pic, &tile_buffers) {
                AV1AcceleratorStatus::Fail => Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                },
                AV1AcceleratorStatus::TryAgain => Step::Return {
                    result: DecodeResult::TryAgain,
                    keep_frame: true,
                },
                AV1AcceleratorStatus::Ok => Step::Next,
            };
        }

        if self.current_frame_header.is_none() {
            if self.spatial_layers_in_side_data() > 1 && !self.accelerator.supports_spatial_layers()
            {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            }

            let Some(parser) = self.parser.as_mut() else {
                return Step::Return {
                    result: DecodeResult::RanOutOfStreamData,
                    keep_frame: false,
                };
            };
            let status = parse_one_av1_frame(&mut ParserAdapter(parser), &mut self.current_frame);
            if status != Av1StatusCode::Ok {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            }
            if self.current_frame.is_none() {
                // No frame was found. Skip the current stream.
                return Step::Next;
            }

            let parser = match self.parser.as_ref() {
                Some(parser) => parser,
                None => {
                    return Step::Return {
                        result: DecodeResult::DecodeError,
                        keep_frame: false,
                    };
                }
            };
            let frame_header = parser.frame_header().clone();
            let obu_headers = parser.obu_headers().to_vec();
            self.current_frame_header = Some(frame_header);
            let av1_obu_headers: Vec<Av1ObuHeader> = obu_headers
                .iter()
                .map(|h| Av1ObuHeader {
                    spatial_id: h.spatial_id,
                    temporal_id: h.temporal_id,
                })
                .collect();
            if has_av1_spatial_layer_obu(&av1_obu_headers)
                && !self.accelerator.supports_spatial_layers()
            {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            }
            if self.accelerator.supports_spatial_layers() {
                // Spec 7.5: OBUs with an extension header must appear in
                // non-decreasing order of spatial_id.
                for header in &obu_headers {
                    if !header.has_extension {
                        continue;
                    }
                    if let Some(previous) = self.temporal_unit_spatial_id {
                        if header.spatial_id < previous {
                            return Step::Return {
                                result: DecodeResult::DecodeError,
                                keep_frame: false,
                            };
                        }
                    }
                    self.temporal_unit_spatial_id = Some(header.spatial_id);
                }
            }

            // Detects a new coded video sequence.
            if parser.sequence_header_changed() {
                let new_sequence_header = parser.sequence_header().clone();
                if !self.accelerator.supports_spatial_layers()
                    && is_av1_spatial_layer_sequence(&to_av1_sequence_header(&new_sequence_header))
                {
                    return Step::Return {
                        result: DecodeResult::DecodeError,
                        keep_frame: false,
                    };
                }

                let new_chroma_sampling =
                    get_av1_chroma_sampling(&new_sequence_header.color_config);
                if new_chroma_sampling != VideoChromaSampling::K420
                    && new_chroma_sampling != VideoChromaSampling::K444
                {
                    return Step::Return {
                        result: DecodeResult::DecodeError,
                        keep_frame: false,
                    };
                }

                let new_profile = av1_profile_to_video_codec_profile(new_sequence_header.profile);
                let Ok(new_bit_depth) = u8::try_from(new_sequence_header.color_config.bitdepth)
                else {
                    return Step::Return {
                        result: DecodeResult::DecodeError,
                        keep_frame: false,
                    };
                };
                if !is_valid_bit_depth(new_bit_depth, new_profile) {
                    return Step::Return {
                        result: DecodeResult::DecodeError,
                        keep_frame: false,
                    };
                }

                let new_frame_size = Size::new(
                    new_sequence_header.max_frame_width,
                    new_sequence_header.max_frame_height,
                );
                let Some(header) = self.current_frame_header.as_ref() else {
                    return Step::Return {
                        result: DecodeResult::DecodeError,
                        keep_frame: false,
                    };
                };
                let mut new_visible_rect = Rect::new(header.width, header.height);

                let too_large = new_frame_size.width() > MAX_DIMENSION
                    || new_frame_size.height() > MAX_DIMENSION
                    || new_frame_size.get_checked_area().unwrap_or(i32::MAX) > MAX_CANVAS;
                if too_large {
                    return Step::Return {
                        result: DecodeResult::DecodeError,
                        keep_frame: false,
                    };
                }
                if !Rect::from_size(new_frame_size).contains_rect(&new_visible_rect) {
                    new_visible_rect = Rect::from_size(new_frame_size);
                }

                let cc = new_sequence_header.color_config;
                let range = if cc.color_range == LIBGAV1_COLOR_RANGE_STUDIO {
                    RangeID::Limited
                } else {
                    RangeID::Full
                };
                let header_color_space = VideoColorSpace::from_ints(
                    i32::from(cc.color_primary),
                    i32::from(cc.transfer_characteristics),
                    i32::from(cc.matrix_coefficients),
                    range,
                );

                // For AV1, the frame colour space is preferred to the container's.
                let mut new_color_space = VideoColorSpace::default();
                if header_color_space.is_specified() {
                    new_color_space = header_color_space;
                } else if self.container_color_space.is_specified() {
                    new_color_space = self.container_color_space;
                }

                let is_color_space_change =
                    new_color_space.is_specified() && new_color_space != self.picture_color_space;

                let structural_change = self
                    .current_sequence_header
                    .as_ref()
                    .is_some_and(|old| requires_hardware_context_reset(old, &new_sequence_header));

                self.current_sequence_header = Some(new_sequence_header.clone());
                self.need_sequence_header = false;
                self.clear_reference_frames();

                // Issue ConfigChange if the sequence header changed
                // significantly, or the visible rect or colour space changed.
                if self.frame_size != new_frame_size
                    || self.visible_rect != new_visible_rect
                    || self.profile != new_profile
                    || self.bit_depth != new_bit_depth
                    || self.chroma_sampling != new_chroma_sampling
                    || is_color_space_change
                    || structural_change
                {
                    self.frame_size = new_frame_size;
                    self.visible_rect = new_visible_rect;
                    self.profile = new_profile;
                    self.bit_depth = new_bit_depth;
                    self.picture_color_space = new_color_space;
                    self.chroma_sampling = new_chroma_sampling;
                    return Step::Return {
                        result: DecodeResult::ConfigChange,
                        keep_frame: true,
                    };
                }
            }
        }

        if self.need_sequence_header {
            // Decoding is not possible without a sequence header, as when
            // seeking a video.
            return Step::Next;
        }

        let Some(frame_header) = self.current_frame_header.clone() else {
            return Step::Next;
        };

        // HDR metadata may be in the container, in the bitstream, or in both.
        if let Some(metadata) = self.parser.as_ref().and_then(|p| p.metadata()).cloned() {
            if metadata.hdr_cll_set {
                self.hdr_metadata_bitstream
                    .set_clli(to_sk_hdr_clli(&metadata.hdr_cll));
            }
            if metadata.hdr_mdcv_set {
                self.hdr_metadata_bitstream
                    .set_mdcv(to_sk_hdr_mdcv(&metadata.hdr_mdcv));
            }
            for itut_t35 in &metadata.itut_t35 {
                set_agtm_from_t35_with_country_code(
                    &mut self.hdr_metadata_bitstream,
                    self.agtm_parser.as_ref(),
                    self.parse_old_syntax,
                    itut_t35.country_code,
                    &itut_t35.payload,
                );
            }
        }

        if frame_header.show_existing_frame {
            let Ok(frame_to_show) = usize::try_from(frame_header.frame_to_show) else {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            };
            if frame_to_show >= NUM_REFERENCE_FRAME_TYPES
                || !self.check_and_clean_up_reference_frames()
            {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            }

            let Some(shown) = self.ref_frames[frame_to_show].clone() else {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            };
            let Some(pic) = shown.borrow().duplicate() else {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            };
            {
                let mut p = pic.borrow_mut();
                p.set_bitstream_id(self.stream_id);
                p.set_dynamic_hdr_metadata(
                    &self.hdr_metadata_bitstream,
                    self.decoder_buffer.as_deref(),
                );
            }
            if !self.output_or_hold_picture(pic.clone()) {
                return Step::Return {
                    result: DecodeResult::DecodeError,
                    keep_frame: false,
                };
            }

            // libgav1 sets `current_frame` to the frame to show. A key frame
            // refreshes every slot and any other frame none (Section 5.9.2).
            debug_assert!(self.current_frame.as_ref().is_some_and(|f| {
                f.frame_type() == FrameType::FrameKey || frame_header.refresh_frame_flags == 0
            }));
            debug_assert!(self.current_frame.as_ref().is_some_and(|f| {
                f.frame_type() != FrameType::FrameKey || frame_header.refresh_frame_flags == 0xff
            }));
            self.update_reference_frames(pic);
            return Step::Next;
        }

        let tile_buffers = self.tile_buffers_vec();
        if tile_buffers.is_empty() {
            // The last ParseOneFrame() call had no tile group, as when a
            // metadata OBU follows the tile group. Ignore it.
            return Step::Next;
        }

        let current_frame_size = Size::new(frame_header.width, frame_header.height);
        if current_frame_size.width() != frame_header.upscaled_width {
            // Super resolution is not supported.
            return Step::Return {
                result: DecodeResult::DecodeError,
                keep_frame: false,
            };
        }

        // The visible rect is the current frame's size: render_width and
        // render_height are only hints to the application.
        let current_visible_rect = Rect::new(frame_header.width, frame_header.height);
        if current_visible_rect != self.visible_rect {
            self.visible_rect = current_visible_rect;
        }

        let apply_grain = frame_header.film_grain_params.apply_grain;
        let pic = if self.secure_handle != 0 {
            self.accelerator
                .create_av1_picture_secure(apply_grain, self.secure_handle)
        } else {
            self.accelerator.create_av1_picture(apply_grain)
        };
        let Some(pic) = pic else {
            return Step::Return {
                result: DecodeResult::RanOutOfSurfaces,
                keep_frame: true,
            };
        };

        {
            let mut p = pic.borrow_mut();
            p.set_visible_rect(current_visible_rect);
            p.set_bitstream_id(self.stream_id);
            p.set_colorspace(self.picture_color_space);
            p.set_dynamic_hdr_metadata(
                &self.hdr_metadata_bitstream,
                self.decoder_buffer.as_deref(),
            );
            p.frame_header = frame_header;
            if let Some(config) = self.decrypt_config.as_ref() {
                p.set_decrypt_config(Some(config.clone()));
            }
        }
        match self.decode_and_output_picture(pic, &tile_buffers) {
            AV1AcceleratorStatus::Fail => Step::Return {
                result: DecodeResult::DecodeError,
                keep_frame: false,
            },
            AV1AcceleratorStatus::TryAgain => Step::Return {
                result: DecodeResult::TryAgain,
                keep_frame: true,
            },
            AV1AcceleratorStatus::Ok => Step::Next,
        }
    }

    /// The tile buffers of the parser, copied so that the decoder can be
    /// borrowed mutably.
    fn tile_buffers_vec(&self) -> Vec<TileBuffer> {
        self.parser
            .as_ref()
            .map_or_else(Vec::new, |parser| parser.tile_buffers().to_vec())
    }

    /// `side_data()->spatial_layers.size()`, or 0 without side data.
    fn spatial_layers_in_side_data(&self) -> usize {
        self.decoder_buffer
            .as_ref()
            .and_then(|buffer| buffer.side_data())
            .map_or(0, |side_data| side_data.spatial_layers.len())
    }

    /// `AV1Decoder::DecodeInternal`.
    fn decode_internal(&mut self) -> DecodeResult {
        if self.parser.is_none() {
            // Decode() is called before SetStream().
            return DecodeResult::RanOutOfStreamData;
        }
        while self.parser.as_ref().is_some_and(|p| p.has_data())
            || self.current_frame_header.is_some()
        {
            match self.decode_step() {
                Step::Next => self.clear_current_frame(),
                Step::Return { result, keep_frame } => {
                    if !keep_frame {
                        self.clear_current_frame();
                    }
                    return result;
                }
            }
        }

        if let Some(pic) = self.spatial_layer_output_pic.take() {
            let ok = {
                let p = pic.borrow();
                self.accelerator.output_picture(&p)
            };
            if !ok {
                return DecodeResult::DecodeError;
            }
        }
        DecodeResult::RanOutOfStreamData
    }
}

impl<B: Libgav1Backend> AcceleratedVideoDecoder for AV1Decoder<B> {
    fn set_stream(&mut self, id: i32, decoder_buffer: Rc<DecoderBuffer>) {
        // The old buffer lives until the end of this function, so the
        // parser's data is not freed while it is in use.
        let _outgoing_decoder_buffer = self.decoder_buffer.replace(decoder_buffer.clone());
        self.stream_id = id;
        self.clear_current_frame();
        // A picture held from an aborted decode must not be output for this
        // buffer.
        self.spatial_layer_output_pic = None;
        self.temporal_unit_spatial_id = None;

        let Some(parser) = self.backend.new_parser(
            decoder_buffer.first(decoder_buffer.size()),
            DEFAULT_OPERATING_POINT,
        ) else {
            self.parser = None;
            self.on_error = true;
            return;
        };
        self.parser = Some(parser);

        if let Some(sequence_header) = self.current_sequence_header.clone() {
            if !self.need_sequence_header {
                if let Some(parser) = self.parser.as_mut() {
                    parser.set_sequence_header(sequence_header);
                }
            }
        }
        self.decrypt_config = decoder_buffer
            .decrypt_config()
            .map(|config| Box::new(config.clone()));
        self.secure_handle = match decoder_buffer.side_data() {
            Some(side_data) if side_data.secure_handle != 0 => side_data.secure_handle,
            _ => 0,
        };

        let status = self.accelerator.set_stream(
            decoder_buffer.first(decoder_buffer.size()),
            self.decrypt_config.as_deref(),
        );
        if status != AV1AcceleratorStatus::Ok {
            self.on_error = true;
        }
    }

    fn flush(&mut self) -> bool {
        self.reset();
        true
    }

    fn reset(&mut self) {
        self.clear_current_frame();
        // The next sequence header must be received before any frame is
        // decoded. `current_sequence_header` is kept, so that the first
        // sequence header after the reset is compared with it.
        self.need_sequence_header = true;
        self.stream_id = 0;
        self.on_error = false;

        self.state = self.backend.new_state();
        self.clear_reference_frames();
        self.parser = None;
        self.decrypt_config = None;
        self.decoder_buffer = None;
        self.hdr_metadata_bitstream.reset();
        self.secure_handle = 0;
    }

    fn decode(&mut self) -> DecodeResult {
        if self.on_error {
            return DecodeResult::DecodeError;
        }
        let result = self.decode_internal();
        self.on_error = result == DecodeResult::DecodeError;
        result
    }

    fn get_pic_size(&self) -> Size {
        self.frame_size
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
        // kMaxVideoFrames + 1 pictures are in the pipeline, plus the reference
        // frames, and twice as many with film grain.
        let pics_in_pipeline = MAX_VIDEO_FRAMES as usize + 1;
        let film_grain = self
            .current_sequence_header
            .as_ref()
            .is_some_and(|header| header.film_grain_params_present);
        (pics_in_pipeline + self.get_num_reference_frames()) * (1 + usize::from(film_grain))
    }

    fn get_num_reference_frames(&self) -> usize {
        NUM_REFERENCE_FRAME_TYPES
    }
}

/// The adapter that lets [`parse_one_av1_frame`] read a [`Libgav1Parser`].
struct ParserAdapter<'a, P: Libgav1Parser>(&'a mut P);

impl<P: Libgav1Parser> Av1ObuParser for ParserAdapter<'_, P> {
    type Frame = P::Frame;

    fn parse_one_frame(&mut self, current_frame: &mut Option<P::Frame>) -> Av1StatusCode {
        self.0.parse_one_frame(current_frame)
    }

    fn sequence_header(&self) -> Av1SequenceHeader {
        to_av1_sequence_header(self.0.sequence_header())
    }
}

/// The operating point 0 fields of `header`, for the SVC helpers.
fn to_av1_sequence_header(header: &ObuSequenceHeader) -> Av1SequenceHeader {
    Av1SequenceHeader {
        operating_points: header.operating_points,
        operating_point_idc: header.operating_point_idc[DEFAULT_OPERATING_POINT as usize],
        level: header.level[DEFAULT_OPERATING_POINT as usize],
    }
}

/// `GetFrameSpatialId`: the spatial_id of the last OBU of the frame, or 0.
fn frame_spatial_id(obu_headers: &[ObuHeader]) -> i32 {
    obu_headers.last().map_or(0, |header| header.spatial_id)
}

/// `AV1ProfileToVideoCodecProfile`.
fn av1_profile_to_video_codec_profile(profile: BitstreamProfile) -> VideoCodecProfile {
    match profile {
        BitstreamProfile::Profile0 => VideoCodecProfile::Av1ProfileMain,
        BitstreamProfile::Profile1 => VideoCodecProfile::Av1ProfileHigh,
        BitstreamProfile::Profile2 => VideoCodecProfile::Av1ProfilePro,
    }
}

/// `IsValidBitDepth` (Spec 6.4.1).
fn is_valid_bit_depth(bit_depth: u8, profile: VideoCodecProfile) -> bool {
    match profile {
        VideoCodecProfile::Av1ProfileMain | VideoCodecProfile::Av1ProfileHigh => {
            bit_depth == 8 || bit_depth == 10
        }
        VideoCodecProfile::Av1ProfilePro => bit_depth == 8 || bit_depth == 10 || bit_depth == 12,
        _ => false,
    }
}

/// `GetAV1ChromaSampling` (Spec 6.4.2).
fn get_av1_chroma_sampling(color_config: &ColorConfig) -> VideoChromaSampling {
    if color_config.is_monochrome {
        return VideoChromaSampling::K400;
    }
    match (color_config.subsampling_x, color_config.subsampling_y) {
        (0, 0) => VideoChromaSampling::K444,
        (1, 0) => VideoChromaSampling::K422,
        (1, 1) => VideoChromaSampling::K420,
        _ => VideoChromaSampling::Unknown,
    }
}

/// `ToSkHdrMDCV`: the chromaticities are in units of 1/65536 and the
/// luminances in 1/256 and 1/16384 nits. The primaries are in R, G, B order.
fn to_sk_hdr_mdcv(mdcv: &Libgav1ObuMetadataHdrMdcv) -> SkHdrMasteringDisplayColorVolume {
    const CHROMA_DENOMINATOR: f32 = 65536.0;
    const LUMA_MAX_DENOMINATOR: f32 = 256.0;
    const LUMA_MIN_DENOMINATOR: f32 = 16384.0;
    SkHdrMasteringDisplayColorVolume {
        primaries: SkColorSpacePrimaries {
            rX: f32::from(mdcv.primary_chromaticity_x[0]) / CHROMA_DENOMINATOR,
            rY: f32::from(mdcv.primary_chromaticity_y[0]) / CHROMA_DENOMINATOR,
            gX: f32::from(mdcv.primary_chromaticity_x[1]) / CHROMA_DENOMINATOR,
            gY: f32::from(mdcv.primary_chromaticity_y[1]) / CHROMA_DENOMINATOR,
            bX: f32::from(mdcv.primary_chromaticity_x[2]) / CHROMA_DENOMINATOR,
            bY: f32::from(mdcv.primary_chromaticity_y[2]) / CHROMA_DENOMINATOR,
            wX: f32::from(mdcv.white_point_chromaticity_x) / CHROMA_DENOMINATOR,
            wY: f32::from(mdcv.white_point_chromaticity_y) / CHROMA_DENOMINATOR,
        },
        max_luminance: mdcv.luminance_max as f32 / LUMA_MAX_DENOMINATOR,
        min_luminance: mdcv.luminance_min as f32 / LUMA_MIN_DENOMINATOR,
    }
}

/// `ToSkHdrCLLI`.
fn to_sk_hdr_clli(cll: &Libgav1ObuMetadataHdrCll) -> SkHdrContentLightLevelInformation {
    SkHdrContentLightLevelInformation {
        max_cll: f32::from(cll.max_cll),
        max_fall: f32::from(cll.max_fall),
    }
}

/// `RequiresHardwareContextReset`: these fields change the GPU memory pools
/// and the context.
fn requires_hardware_context_reset(
    old_header: &ObuSequenceHeader,
    new_header: &ObuSequenceHeader,
) -> bool {
    old_header.use_128x128_superblock != new_header.use_128x128_superblock
        || old_header.film_grain_params_present != new_header.film_grain_params_present
        || old_header.enable_cdef != new_header.enable_cdef
        || old_header.enable_restoration != new_header.enable_restoration
        || old_header.enable_superres != new_header.enable_superres
        || old_header.enable_filter_intra != new_header.enable_filter_intra
        || old_header.enable_intra_edge_filter != new_header.enable_intra_edge_filter
        || old_header.enable_interintra_compound != new_header.enable_interintra_compound
        || old_header.enable_masked_compound != new_header.enable_masked_compound
        || old_header.enable_warped_motion != new_header.enable_warped_motion
        || old_header.enable_dual_filter != new_header.enable_dual_filter
        || old_header.enable_order_hint != new_header.enable_order_hint
        || old_header.order_hint_bits != new_header.order_hint_bits
        || old_header.enable_jnt_comp != new_header.enable_jnt_comp
        || old_header.enable_ref_frame_mvs != new_header.enable_ref_frame_mvs
}

/// `libgav1::IsIntraFrame`.
fn is_intra_frame(frame_type: FrameType) -> bool {
    matches!(frame_type, FrameType::FrameKey | FrameType::FrameIntraOnly)
}
