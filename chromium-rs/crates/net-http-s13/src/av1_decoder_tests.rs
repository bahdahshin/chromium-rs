// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `media/gpu/av1_decoder_unittest.cc` that need no AV1
//! test data file.
//!
//! The C++ tests parse real AV1 streams with libgav1. Here the parser is a fake
//! ([`FakeBackend`]): each buffer is registered with the frames that the parser
//! yields for it, with their sequence and frame headers. The values in those
//! scripts are the ones the C++ tests check, so these tests check what the
//! decoder does with the parser's output. They do not parse any bitstream.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_gpu_s1::accelerated_video_decoder::{AcceleratedVideoDecoder, DecodeResult};
use media_gpu_s1::av1_picture::{AV1Picture, AV1PictureRef};
use media_gpu_s1::libgav1::{BitstreamProfile, FrameType};
use media_parsers_s1::av1_svc_utils::Av1StatusCode;
use ui_gfx_s5::hdr_metadata::{HdrMetadata, SkHdrAgtmParser};

use crate::av1_decoder::{
    AV1Accelerator, AV1AcceleratorStatus, AV1Decoder, AV1ReferenceFrameVector, ColorConfig,
    FilmGrainParams, Libgav1Backend, Libgav1DecoderState, Libgav1Frame, Libgav1Parser,
    ObuFrameHeader, ObuHeader, ObuMetadata, ObuSequenceHeader, TileBuffer,
    NUM_REFERENCE_FRAME_TYPES,
};
use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrAdaptiveGlobalToneMap;

/// A frame buffer of the fake parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FakeFrame {
    frame_type: FrameType,
}

impl Libgav1Frame for FakeFrame {
    fn frame_type(&self) -> FrameType {
        self.frame_type
    }
}

/// One frame that the fake parser yields, or the error it reports.
#[derive(Clone, Debug)]
struct ScriptedUnit {
    status: Av1StatusCode,
    /// The sequence header this frame carries, if any.
    sequence_header: Option<ObuSequenceHeader>,
    frame_header: ObuFrameHeader,
    obu_headers: Vec<ObuHeader>,
    tile_buffers: Vec<TileBuffer>,
    metadata: Option<ObuMetadata>,
}

impl ScriptedUnit {
    fn frame(sequence_header: Option<ObuSequenceHeader>, frame_header: ObuFrameHeader) -> Self {
        Self {
            status: Av1StatusCode::Ok,
            sequence_header,
            frame_header,
            obu_headers: vec![ObuHeader::default()],
            tile_buffers: vec![TileBuffer {
                data_offset: 0,
                size: 1,
            }],
            metadata: None,
        }
    }

    fn error() -> Self {
        Self {
            status: Av1StatusCode::BitstreamError,
            ..Self::frame(None, ObuFrameHeader::default())
        }
    }
}

/// The reference slots, shared by the fake parser and the fake state as in
/// libgav1, where both point at the same `DecoderState`.
type Refs = Rc<RefCell<[Option<FakeFrame>; NUM_REFERENCE_FRAME_TYPES]>>;

/// The fake `ObuParser`.
struct FakeParser {
    refs: Refs,
    units: VecDeque<ScriptedUnit>,
    sequence_header: ObuSequenceHeader,
    sequence_header_changed: bool,
    frame_header: ObuFrameHeader,
    obu_headers: Vec<ObuHeader>,
    tile_buffers: Vec<TileBuffer>,
    metadata: Option<ObuMetadata>,
}

impl Libgav1Parser for FakeParser {
    type Frame = FakeFrame;

    fn has_data(&self) -> bool {
        !self.units.is_empty()
    }

    fn parse_one_frame(&mut self, current_frame: &mut Option<FakeFrame>) -> Av1StatusCode {
        let Some(unit) = self.units.pop_front() else {
            return Av1StatusCode::BitstreamError;
        };
        if unit.status != Av1StatusCode::Ok {
            return unit.status;
        }
        self.sequence_header_changed = unit.sequence_header.is_some();
        if let Some(sequence_header) = unit.sequence_header {
            // A new sequence header clears the reference frames, as in libgav1.
            *self.refs.borrow_mut() = Default::default();
            self.sequence_header = sequence_header;
        }
        *current_frame = Some(FakeFrame {
            frame_type: unit.frame_header.frame_type,
        });
        self.frame_header = unit.frame_header;
        self.obu_headers = unit.obu_headers;
        self.tile_buffers = unit.tile_buffers;
        self.metadata = unit.metadata;
        Av1StatusCode::Ok
    }

    fn sequence_header(&self) -> &ObuSequenceHeader {
        &self.sequence_header
    }

    fn set_sequence_header(&mut self, sequence_header: ObuSequenceHeader) {
        self.sequence_header = sequence_header;
    }

    fn sequence_header_changed(&self) -> bool {
        self.sequence_header_changed
    }

    fn frame_header(&self) -> &ObuFrameHeader {
        &self.frame_header
    }

    fn obu_headers(&self) -> &[ObuHeader] {
        &self.obu_headers
    }

    fn tile_buffers(&self) -> &[TileBuffer] {
        &self.tile_buffers
    }

    fn metadata(&self) -> Option<&ObuMetadata> {
        self.metadata.as_ref()
    }
}

/// The fake `DecoderState`: the reference slots hold the frames that the
/// parser refreshed.
struct FakeState {
    refs: Refs,
}

impl Libgav1DecoderState for FakeState {
    type Frame = FakeFrame;

    fn reference_frame_is_set(&self, index: usize) -> bool {
        self.refs.borrow().get(index).is_some_and(Option::is_some)
    }

    fn update_reference_frames(
        &mut self,
        current_frame: Option<FakeFrame>,
        refresh_frame_flags: i32,
    ) {
        let mut refs = self.refs.borrow_mut();
        for (i, slot) in refs.iter_mut().enumerate() {
            if (refresh_frame_flags >> i) & 1 != 0 {
                *slot = current_frame;
            }
        }
    }
}

type Scripts = Rc<RefCell<HashMap<Vec<u8>, Vec<ScriptedUnit>>>>;

/// The fake backend. The parser of a buffer yields the frames registered for
/// the buffer's bytes. A buffer with no script has no frames.
struct FakeBackend {
    scripts: Scripts,
    refs: Refs,
}

impl Libgav1Backend for FakeBackend {
    type State = FakeState;
    type Parser = FakeParser;

    fn new_state(&mut self) -> FakeState {
        self.refs = Rc::new(RefCell::new(Default::default()));
        FakeState {
            refs: self.refs.clone(),
        }
    }

    fn new_parser(&mut self, data: &[u8], _operating_point: u32) -> Option<FakeParser> {
        let units = self.scripts.borrow().get(data).cloned().unwrap_or_default();
        Some(FakeParser {
            refs: self.refs.clone(),
            units: VecDeque::from(units),
            sequence_header: ObuSequenceHeader::default(),
            sequence_header_changed: false,
            frame_header: ObuFrameHeader::default(),
            obu_headers: Vec::new(),
            tile_buffers: Vec::new(),
            metadata: None,
        })
    }
}

/// What the accelerator saw in one `SubmitDecode` call.
#[derive(Debug)]
struct Submit {
    picture: usize,
    frame_header: ObuFrameHeader,
    sequence_header: ObuSequenceHeader,
    tile_buffers_non_empty: bool,
    data: Vec<u8>,
}

/// The state that the test and the accelerator share.
#[derive(Default)]
struct Recorder {
    create_results: VecDeque<Option<AV1PictureRef<ObuFrameHeader>>>,
    submit_results: VecDeque<AV1AcceleratorStatus>,
    creates: Vec<bool>,
    submits: Vec<Submit>,
    outputs: Vec<usize>,
    supports_spatial_layers: bool,
}

/// The accelerator. Its results are the ones queued in the [`Recorder`]; when
/// the queue is empty, it creates no picture, submits successfully and outputs
/// successfully.
struct RecordingAccelerator {
    recorder: Rc<RefCell<Recorder>>,
}

impl AV1Accelerator for RecordingAccelerator {
    fn create_av1_picture(&mut self, apply_grain: bool) -> Option<AV1PictureRef<ObuFrameHeader>> {
        let mut recorder = self.recorder.borrow_mut();
        recorder.creates.push(apply_grain);
        recorder.create_results.pop_front().flatten()
    }

    fn submit_decode(
        &mut self,
        pic: &AV1Picture<ObuFrameHeader>,
        sequence_header: &ObuSequenceHeader,
        _ref_frames: &AV1ReferenceFrameVector,
        tile_buffers: &[TileBuffer],
        data: &[u8],
    ) -> AV1AcceleratorStatus {
        let mut recorder = self.recorder.borrow_mut();
        recorder.submits.push(Submit {
            picture: std::ptr::from_ref(pic) as usize,
            frame_header: pic.frame_header.clone(),
            sequence_header: sequence_header.clone(),
            tile_buffers_non_empty: !tile_buffers.is_empty(),
            data: data.to_vec(),
        });
        recorder
            .submit_results
            .pop_front()
            .unwrap_or(AV1AcceleratorStatus::Ok)
    }

    fn output_picture(&mut self, pic: &AV1Picture<ObuFrameHeader>) -> bool {
        let mut recorder = self.recorder.borrow_mut();
        recorder.outputs.push(std::ptr::from_ref(pic) as usize);
        true
    }

    fn supports_spatial_layers(&self) -> bool {
        self.recorder.borrow().supports_spatial_layers
    }
}

/// An SkHdrAgtmParser that parses nothing. The tests here have no AGTM data.
struct NoAgtmParser;

impl SkHdrAgtmParser for NoAgtmParser {
    fn parse(&self, _data: &[u8]) -> Option<SkHdrAdaptiveGlobalToneMap> {
        None
    }

    fn default_hdr_reference_white(&self) -> f32 {
        203.0
    }
}

/// The decoder and the fakes, as `AV1DecoderTest` has them.
struct Harness {
    decoder: AV1Decoder<FakeBackend>,
    recorder: Rc<RefCell<Recorder>>,
    scripts: Scripts,
    bitstream_id: i32,
}

impl Harness {
    fn new() -> Self {
        let recorder = Rc::new(RefCell::new(Recorder::default()));
        let scripts: Scripts = Rc::new(RefCell::new(HashMap::new()));
        let decoder = AV1Decoder::new(
            FakeBackend {
                scripts: scripts.clone(),
                refs: Rc::new(RefCell::new(Default::default())),
            },
            Box::new(RecordingAccelerator {
                recorder: recorder.clone(),
            }),
            VideoCodecProfile::Unknown,
            VideoColorSpace::default(),
            Box::new(NoAgtmParser),
            false,
        );
        Self {
            decoder,
            recorder,
            scripts,
            bitstream_id: 0,
        }
    }

    /// `AV1DecoderTest::Decode`: sets `bytes` as the next stream, registers the
    /// parser's frames for it, and decodes until the decoder stops.
    fn decode(&mut self, bytes: &[u8], units: Vec<ScriptedUnit>) -> Vec<DecodeResult> {
        self.scripts.borrow_mut().insert(bytes.to_vec(), units);
        let buffer = Rc::new(DecoderBuffer::copy_from(bytes));
        self.decoder.set_stream(self.bitstream_id, buffer);
        self.bitstream_id += 1;

        let mut results = Vec::new();
        loop {
            let result = self.decoder.decode();
            results.push(result);
            if matches!(
                result,
                DecodeResult::DecodeError
                    | DecodeResult::RanOutOfStreamData
                    | DecodeResult::TryAgain
            ) {
                return results;
            }
        }
    }
}

/// A profile 0, 8-bit, 4:2:0 sequence header of `width` x `height`.
fn profile0_sequence_header(width: i32, height: i32) -> ObuSequenceHeader {
    ObuSequenceHeader {
        profile: BitstreamProfile::Profile0,
        color_config: ColorConfig {
            bitdepth: 8,
            subsampling_x: 1,
            subsampling_y: 1,
            ..ColorConfig::default()
        },
        operating_points: 1,
        max_frame_width: width,
        max_frame_height: height,
        ..ObuSequenceHeader::default()
    }
}

/// A shown key frame of `width` x `height`, with every reference slot refreshed.
fn key_frame_header(width: i32, height: i32) -> ObuFrameHeader {
    ObuFrameHeader {
        frame_type: FrameType::FrameKey,
        show_frame: true,
        refresh_frame_flags: 0xff,
        width,
        height,
        upscaled_width: width,
        render_width: width,
        render_height: height,
        film_grain_params: FilmGrainParams::default(),
        ..ObuFrameHeader::default()
    }
}

#[test]
fn decode_invalid_obu() {
    let mut harness = Harness::new();
    let results = harness.decode(b"ThisIsInvalidData", vec![ScriptedUnit::error()]);
    assert_eq!(results, vec![DecodeResult::DecodeError]);
}

#[test]
fn decode_empty_obu() {
    let mut harness = Harness::new();
    let results = harness.decode(b"", Vec::new());
    assert_eq!(results, vec![DecodeResult::RanOutOfStreamData]);
}

#[test]
fn decode_one_i_frame() {
    const FRAME_SIZE: (i32, i32) = (320, 240);
    let bytes = b"av1-I-frame-320x240 (scripted)";
    let mut harness = Harness::new();
    let picture = AV1Picture::<ObuFrameHeader>::default();
    let picture = Rc::new(RefCell::new(picture));
    let picture_address = picture.as_ptr() as usize;
    {
        let mut recorder = harness.recorder.borrow_mut();
        recorder.create_results.push_back(Some(picture));
        recorder.submit_results.push_back(AV1AcceleratorStatus::Ok);
    }
    let unit = ScriptedUnit::frame(
        Some(profile0_sequence_header(FRAME_SIZE.0, FRAME_SIZE.1)),
        key_frame_header(FRAME_SIZE.0, FRAME_SIZE.1),
    );
    let results = harness.decode(bytes, vec![unit]);
    assert_eq!(
        results,
        vec![DecodeResult::ConfigChange, DecodeResult::RanOutOfStreamData]
    );

    let recorder = harness.recorder.borrow();
    assert_eq!(recorder.creates, vec![false]);
    assert_eq!(recorder.submits.len(), 1);
    let submit = &recorder.submits[0];
    assert_eq!(submit.picture, picture_address);
    assert_eq!(submit.frame_header.width, 320);
    assert_eq!(submit.frame_header.height, 240);
    assert_eq!(submit.frame_header.render_width, 320);
    assert_eq!(submit.frame_header.render_height, 240);
    assert!(!submit.frame_header.show_existing_frame);
    assert!(submit.frame_header.show_frame);
    assert_eq!(submit.sequence_header.profile, BitstreamProfile::Profile0);
    assert_eq!(submit.sequence_header.color_config.bitdepth, 8);
    assert_eq!(submit.sequence_header.color_config.subsampling_x, 1);
    assert_eq!(submit.sequence_header.color_config.subsampling_y, 1);
    assert!(!submit.sequence_header.color_config.is_monochrome);
    assert_eq!(submit.sequence_header.max_frame_width, 320);
    assert_eq!(submit.sequence_header.max_frame_height, 240);
    assert!(!submit.sequence_header.film_grain_params_present);
    assert!(submit.tile_buffers_non_empty);
    assert_eq!(submit.data, bytes);
    assert_eq!(recorder.outputs, vec![picture_address]);
    assert_eq!(harness.decoder.get_pic_size().width(), 320);
    assert_eq!(harness.decoder.get_pic_size().height(), 240);
    assert_eq!(
        harness.decoder.get_profile(),
        VideoCodecProfile::Av1ProfileMain
    );
    assert_eq!(harness.decoder.get_bit_depth(), 8);
    assert_eq!(
        harness.decoder.get_chroma_sampling(),
        VideoChromaSampling::K420
    );
}

/// Two sequence headers that differ only in the coding tools, as in
/// `ConfigChangeOnSequenceHeaderToolFlags`. The second one changes
/// `enable_order_hint` and `enable_ref_frame_mvs`, which must give a config change.
fn tool_flag_sequence_headers() -> (ObuSequenceHeader, ObuSequenceHeader) {
    let a = ObuSequenceHeader {
        order_hint_bits: 0,
        ..profile0_sequence_header(1280, 720)
    };
    let b = ObuSequenceHeader {
        enable_order_hint: true,
        enable_ref_frame_mvs: true,
        enable_jnt_comp: true,
        order_hint_bits: 7,
        ..profile0_sequence_header(1280, 720)
    };
    (a, b)
}

#[test]
fn config_change_on_sequence_header_tool_flags() {
    let (seq_a, seq_b) = tool_flag_sequence_headers();
    let expected = vec![DecodeResult::ConfigChange, DecodeResult::RanOutOfStreamData];
    let mut harness = Harness::new();

    let bytes_a = b"sequence A";
    harness
        .recorder
        .borrow_mut()
        .create_results
        .push_back(Some(Rc::new(RefCell::new(AV1Picture::default()))));
    let unit_a = ScriptedUnit::frame(Some(seq_a.clone()), key_frame_header(1280, 720));
    assert_eq!(harness.decode(bytes_a, vec![unit_a]), expected);
    {
        let recorder = harness.recorder.borrow();
        assert_eq!(recorder.submits.len(), 1);
        assert_eq!(recorder.submits[0].sequence_header, seq_a);
    }

    let bytes_b = b"sequence B";
    harness
        .recorder
        .borrow_mut()
        .create_results
        .push_back(Some(Rc::new(RefCell::new(AV1Picture::default()))));
    let unit_b = ScriptedUnit::frame(Some(seq_b.clone()), key_frame_header(1280, 720));
    assert_eq!(harness.decode(bytes_b, vec![unit_b]), expected);
    let recorder = harness.recorder.borrow();
    assert_eq!(recorder.submits.len(), 2);
    assert_eq!(recorder.submits[1].sequence_header, seq_b);
    assert_ne!(seq_a.order_hint_bits, seq_b.order_hint_bits);
    assert_eq!(seq_a.max_frame_width, seq_b.max_frame_width);
    assert_eq!(seq_a.max_frame_height, seq_b.max_frame_height);
}

#[test]
fn reset_then_config_change_on_sequence_header_tool_flags() {
    let (seq_a, seq_b) = tool_flag_sequence_headers();
    let expected = vec![DecodeResult::ConfigChange, DecodeResult::RanOutOfStreamData];
    let mut harness = Harness::new();

    let bytes_a = b"sequence A";
    harness
        .recorder
        .borrow_mut()
        .create_results
        .push_back(Some(Rc::new(RefCell::new(AV1Picture::default()))));
    let unit_a = ScriptedUnit::frame(Some(seq_a.clone()), key_frame_header(1280, 720));
    assert_eq!(harness.decode(bytes_a, vec![unit_a]), expected);
    assert_eq!(harness.decoder.get_pic_size().width(), 1280);
    assert_eq!(harness.decoder.get_pic_size().height(), 720);

    harness.decoder.reset();
    assert_eq!(harness.decoder.get_pic_size().width(), 1280);
    assert_eq!(harness.decoder.get_pic_size().height(), 720);
    assert_eq!(
        harness.decoder.get_profile(),
        VideoCodecProfile::Av1ProfileMain
    );
    assert_eq!(harness.decoder.get_bit_depth(), 8);

    // A frame without a sequence header after the reset is a decode error.
    let headerless = b"headerless frame";
    assert_eq!(
        harness.decode(headerless, vec![ScriptedUnit::error()]),
        vec![DecodeResult::DecodeError]
    );
    assert_eq!(harness.recorder.borrow().creates.len(), 1);
    assert_eq!(harness.recorder.borrow().submits.len(), 1);

    harness.decoder.reset();

    let bytes_b = b"sequence B";
    harness
        .recorder
        .borrow_mut()
        .create_results
        .push_back(Some(Rc::new(RefCell::new(AV1Picture::default()))));
    let unit_b = ScriptedUnit::frame(Some(seq_b.clone()), key_frame_header(1280, 720));
    assert_eq!(harness.decode(bytes_b, vec![unit_b]), expected);
    let recorder = harness.recorder.borrow();
    assert_eq!(recorder.submits.len(), 2);
    assert_eq!(recorder.submits[1].sequence_header, seq_b);
    assert_ne!(seq_a.order_hint_bits, seq_b.order_hint_bits);
    assert_eq!(seq_a.max_frame_width, seq_b.max_frame_width);
    assert_eq!(seq_a.max_frame_height, seq_b.max_frame_height);
}

#[test]
fn duplicate_preserves_dynamic_hdr_metadata() {
    let mut pic: AV1Picture<ObuFrameHeader> = AV1Picture::default();
    let mut hdr_metadata = HdrMetadata::default();
    hdr_metadata.set_agtm(SkHdrAdaptiveGlobalToneMap {
        hdr_reference_white: 203.0101,
        headroom_adaptive_tone_map: None,
    });
    pic.set_dynamic_hdr_metadata(&hdr_metadata, None);
    assert!(pic.dynamic_hdr_metadata().has_agtm());

    let dup = pic.duplicate().expect("a duplicate picture");
    let dup = dup.borrow();
    assert!(dup.dynamic_hdr_metadata().has_agtm());
    let agtm = dup
        .dynamic_hdr_metadata()
        .get_agtm()
        .expect("the AGTM metadata");
    assert_eq!(agtm.hdr_reference_white, 203.0101);
}
