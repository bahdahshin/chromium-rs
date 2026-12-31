// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/davxd_video_decoder_base.h` and
//! `media/filters/davxd_video_decoder_base.cc`.
//!
//! The C++ class is a base class with virtual hooks for the codec library. In
//! Rust the state and the helpers are in [`DavXdVideoDecoderBase`], the hooks
//! are the [`DavXdCodec`] trait, and [`DavXdVideoDecoder`] joins the two and
//! implements [`VideoDecoder`].
//!
//! The picture memory is not a C pointer. Each picture is a range of one
//! [`FrameBufferPool`] buffer, and the codec library reads and writes it through
//! the offsets that [`DavXdPicture::set_layout`] receives.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use media_base_s1::agtm::set_agtm_from_t35_with_country_code;
use media_base_s10::frame_buffer_pool::{FrameBufferHandle, FrameBufferPool};
use media_base_s10::hdr_metadata_reordering_map::HdrMetadataReorderingMap;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::video_codecs::{get_codec_name, VideoCodec};
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::{VideoChromaSampling, VideoPixelFormat};
use media_base_s5::decoder::{Decoder, VideoDecoderType};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::audio_decoder::CdmContext;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::{
    get_recommended_thread_count, DecodeCb, InitCb, OutputCb, VideoDecoder,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::hdr_metadata::{HdrMetadata, SkHdrAgtmParser};

use crate::offloading_video_decoder::{OffloadState, OffloadableVideoDecoder};

/// `GetDecoderThreadCounts`: the tile and frame thread counts for a coded
/// height. Returns `(tile_threads, frame_threads)`.
pub fn get_decoder_thread_counts(coded_height: i32) -> (i32, i32) {
    // Tile thread counts based on currently available content. Recommended by
    // YouTube, while frame thread values fit within
    // limits::kMaxVideoDecodeThreads.
    //
    // Since 720p playback isn't smooth without 3 frame threads, the tile thread
    // count is slightly lower than the content can use.
    if coded_height >= 700 {
        (4, 3)
    } else if coded_height >= 300 {
        (3, 2)
    } else {
        (2, 2)
    }
}

/// `ToVideoPixelFormat`: the pixel format of a chroma sampling and bit depth.
/// Single plane monochrome images are converted to standard three plane ones,
/// since Chromium does not support single Y plane images. Unsupported bit depths
/// give `PIXEL_FORMAT_UNKNOWN`. The C++ `DLOG(ERROR)` is left out.
pub fn to_video_pixel_format(
    chroma_sampling: VideoChromaSampling,
    bit_depth: i32,
) -> VideoPixelFormat {
    match chroma_sampling {
        VideoChromaSampling::K400 | VideoChromaSampling::K420 => match bit_depth {
            8 => VideoPixelFormat::I420,
            10 => VideoPixelFormat::Yuv420P10,
            12 => VideoPixelFormat::Yuv420P12,
            _ => VideoPixelFormat::Unknown,
        },
        VideoChromaSampling::K422 => match bit_depth {
            8 => VideoPixelFormat::I422,
            10 => VideoPixelFormat::Yuv422P10,
            12 => VideoPixelFormat::Yuv422P12,
            _ => VideoPixelFormat::Unknown,
        },
        VideoChromaSampling::K444 => match bit_depth {
            8 => VideoPixelFormat::I444,
            10 => VideoPixelFormat::Yuv444P10,
            12 => VideoPixelFormat::Yuv444P12,
            _ => VideoPixelFormat::Unknown,
        },
        VideoChromaSampling::Unknown => VideoPixelFormat::Unknown,
    }
}

/// `LogDecoderMessage`: the text of one message of the codec library, with the
/// trailing newline removed. Returns `None` for an empty message. The C++
/// function only does this under `DCHECK_IS_ON()`, and then logs the text with
/// `DLOG(ERROR)`; the logging is left out.
pub fn decoder_log_text(message: &str) -> Option<&str> {
    if message.is_empty() {
        return None;
    }
    Some(message.strip_suffix('\n').unwrap_or(message))
}

/// `ReleaseDecoderBuffer`: releases the reference that the codec library holds
/// on an input buffer. In Rust the reference is an `Arc`, and dropping it is the
/// release.
pub fn release_decoder_buffer(opaque: Option<Arc<DecoderBuffer>>) {
    drop(opaque);
}

/// `RefCountedUV16Data`: the bytes of a plane of `count` 16-bit values, all
/// `fill_value`. The bytes are in native byte order, as the C++ memory is.
#[derive(Debug)]
pub struct RefCountedUV16Data {
    uv_data: Vec<u8>,
}

impl RefCountedUV16Data {
    /// `RefCountedUV16Data::RefCountedUV16Data`.
    pub fn new(count: usize, fill_value: u16) -> Self {
        let fill = fill_value.to_ne_bytes();
        let mut uv_data = Vec::with_capacity(count.saturating_mul(2));
        for _ in 0..count {
            uv_data.extend_from_slice(&fill);
        }
        Self { uv_data }
    }

    /// `RefCountedUV16Data::AsSpan`: the bytes of the plane.
    pub fn as_span(&self) -> &[u8] {
        &self.uv_data
    }
}

/// `FrameBufferData`: the data of one picture, which is the allocator data of
/// the codec library. It owns the range of the [`FrameBufferPool`] buffer that
/// holds the picture, and releases it when dropped.
pub struct FrameBufferData {
    /// The pool buffer, `fb_priv` in C++.
    handle: FrameBufferHandle,
    /// The pool that owns `handle`.
    frame_pool: Arc<FrameBufferPool>,
    /// Chroma subsampling of the picture.
    chroma_sampling: VideoChromaSampling,
    /// Byte strides of the luma and chroma planes.
    y_stride: usize,
    uv_stride: usize,
    /// The bytes of each plane, as offsets into the pool buffer. An empty range
    /// for a missing chroma plane.
    y_span: Range<usize>,
    u_span: Range<usize>,
    v_span: Range<usize>,
}

impl FrameBufferData {
    /// `FrameBufferData::FrameBufferData`.
    #[allow(clippy::too_many_arguments)]
    fn new(
        handle: FrameBufferHandle,
        frame_pool: Arc<FrameBufferPool>,
        chroma_sampling: VideoChromaSampling,
        y_stride: usize,
        uv_stride: usize,
        y_span: Range<usize>,
        u_span: Range<usize>,
        v_span: Range<usize>,
    ) -> Self {
        Self {
            handle,
            frame_pool,
            chroma_sampling,
            y_stride,
            uv_stride,
            y_span,
            u_span,
            v_span,
        }
    }

    /// The chroma subsampling of the picture.
    pub fn chroma_sampling(&self) -> VideoChromaSampling {
        self.chroma_sampling
    }
}

impl Drop for FrameBufferData {
    /// `FrameBufferData::~FrameBufferData`: releases the pool buffer.
    fn drop(&mut self) {
        self.frame_pool.release_frame_buffer(&self.handle);
    }
}

/// The layout that [`allocate_picture_buffer`] gives a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureLayout {
    /// Byte strides of the luma and chroma planes.
    pub strides: [isize; 2],
    /// Offsets of the planes in the pool buffer. The chroma planes are `None`
    /// when the picture has no chroma.
    pub planes: [Option<usize>; 3],
}

/// `AllocatePictureBuffer`: allocates the memory of a picture from the pool.
/// Returns the layout and the allocator data, or `None` when the picture cannot
/// be allocated (the C++ function returns -1). It also returns `None` when a
/// size does not fit in `usize`, when the alignment is zero, and when the planes
/// do not fit in the buffer that the pool returns. The C++ code CHECKs the
/// last of these, and it takes the alignment modulo.
///
/// # Panics
///
/// Panics when a stride is negative, as the C++ function checks it with
/// `checked_cast`.
pub fn allocate_picture_buffer(
    width: i32,
    height: i32,
    bit_depth: i32,
    chroma_sampling: VideoChromaSampling,
    alignment: usize,
    frame_pool: &Arc<FrameBufferPool>,
) -> Option<(PictureLayout, Box<FrameBufferData>)> {
    if chroma_sampling == VideoChromaSampling::Unknown || width <= 0 || height <= 0 {
        return None;
    }
    // The C++ code takes the alignment modulo, so zero is not valid.
    if alignment == 0 {
        return None;
    }

    // Copy of dav1d_default_picture_alloc() dav1d 1.5.1, adapted to use
    // FrameBufferPool.
    let hbd = i64::from(bit_depth > 8);
    let aligned_w = (i64::from(width) + 127) & !127;
    let aligned_h = (i64::from(height) + 127) & !127;
    let has_chroma = chroma_sampling != VideoChromaSampling::K400;
    let ss_ver = i64::from(chroma_sampling == VideoChromaSampling::K420);
    let ss_hor = i64::from(chroma_sampling != VideoChromaSampling::K444);
    let alignment_i64 = i64::try_from(alignment).ok()?;
    let mut y_stride = aligned_w << hbd;
    let mut uv_stride = if has_chroma { y_stride >> ss_hor } else { 0 };
    // Due to how mapping of addresses to sets works in most L1 and L2 cache
    // implementations, strides of multiples of certain power-of-two numbers
    // may cause multiple rows of the same superblock to map to the same set,
    // causing evictions of previous rows resulting in a reduction in cache
    // hit rate. Avoid that by slightly padding the stride when necessary.
    if y_stride & 1023 == 0 {
        y_stride += alignment_i64;
    }
    if uv_stride & 1023 == 0 && has_chroma {
        uv_stride += alignment_i64;
    }
    // `checked_cast` in C++ CHECKs that the strides are not negative.
    let (Ok(y_stride_sz), Ok(uv_stride_sz)) =
        (usize::try_from(y_stride), usize::try_from(uv_stride))
    else {
        panic!("CHECK failed: a stride is negative");
    };
    let y_sz = y_stride_sz.checked_mul(usize::try_from(aligned_h).ok()?)?;
    let uv_sz = uv_stride_sz.checked_mul(usize::try_from(aligned_h >> ss_ver).ok()?)?;
    let pic_size = y_sz.checked_add(uv_sz.checked_mul(2)?)?;
    let strides = [
        isize::try_from(y_stride).ok()?,
        isize::try_from(uv_stride).ok()?,
    ];

    // FrameBufferPool doesn't provide alignment and it's not easy to add, so we
    // over-allocate by the alignment and adjust accordingly. Over-allocating by
    // 2 * alignment ensures this is safe to do and satisfies the requirement
    // that data is padded _AND_ aligned by `alignment`.
    let alloc_size = pic_size.checked_add(alignment.checked_mul(2)?)?;
    let handle = frame_pool.get_frame_buffer(alloc_size)?;

    // Find the spans of the planes in the buffer. The first offset is the
    // alignment minus the address modulo the alignment, as in C++, so it is
    // never zero.
    let spans = {
        let data = handle.data();
        let address = data.as_ptr() as usize;
        let adjust = alignment - address % alignment;
        let y_start = adjust;
        let y_end = y_start.checked_add(y_sz);
        let u_start = y_end;
        let u_end = u_start.and_then(|s| s.checked_add(uv_sz));
        let v_start = u_end;
        let v_end = v_start.and_then(|s| s.checked_add(uv_sz));
        let y_span = y_end.map(|end| y_start..end);
        let (u_span, v_span) = if has_chroma {
            (
                u_start.zip(u_end).map(|(s, e)| s..e),
                v_start.zip(v_end).map(|(s, e)| s..e),
            )
        } else {
            (Some(0..0), Some(0..0))
        };
        match (y_span, u_span, v_span) {
            (Some(y), Some(u), Some(v))
                if y.end <= data.len() && u.end <= data.len() && v.end <= data.len() =>
            {
                Some((y, u, v))
            }
            _ => None,
        }
    };
    let Some((y_span, u_span, v_span)) = spans else {
        // The buffer is too small for the planes. Give it back to the pool, as
        // the picture is not made.
        frame_pool.release_frame_buffer(&handle);
        return None;
    };

    let planes = [
        Some(y_span.start),
        has_chroma.then_some(u_span.start),
        has_chroma.then_some(v_span.start),
    ];
    let data = Box::new(FrameBufferData::new(
        handle,
        Arc::clone(frame_pool),
        chroma_sampling,
        y_stride_sz,
        uv_stride_sz,
        y_span,
        u_span,
        v_span,
    ));
    Some((PictureLayout { strides, planes }, data))
}

/// `ReleasePictureBuffer`: releases the memory of a picture to the pool.
pub fn release_picture_buffer(allocator_data: Box<FrameBufferData>) {
    drop(allocator_data);
}

/// One `itut_t35` metadata entry of a picture: the country code and the payload
/// without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItuT35Payload<'a> {
    pub country_code: u8,
    pub payload: &'a [u8],
}

/// The picture of the codec library, with the fields that the base class uses.
/// C++ takes the fields from `Dav1dPicture` and `Dav2dPicture`.
pub trait DavXdPicture {
    /// `p.p.w`.
    fn width(&self) -> i32;
    /// `p.p.h`.
    fn height(&self) -> i32;
    /// `p.p.bpc`.
    fn bit_depth(&self) -> i32;
    /// `p.m.timestamp`, in microseconds.
    fn timestamp_micros(&self) -> i64;
    /// `itut_t35` and `n_itut_t35`: the metadata entries of the picture.
    fn itut_t35(&self) -> Vec<ItuT35Payload<'_>>;
    /// `allocator_data`: the memory of the picture, if it was allocated.
    fn allocator_data(&self) -> Option<&FrameBufferData>;
    /// Sets the strides and the plane offsets, which the codec library uses.
    fn set_layout(&mut self, layout: PictureLayout);
    /// Sets `allocator_data`.
    fn set_allocator_data(&mut self, data: Option<Box<FrameBufferData>>);
    /// Takes `allocator_data`, leaving none.
    fn take_allocator_data(&mut self) -> Option<Box<FrameBufferData>>;
}

/// `AllocateCustomPicture`: the allocation callback of the codec library. It
/// returns true on success, where the C++ code returns 0.
pub fn allocate_custom_picture<P: DavXdPicture>(
    p: &mut P,
    alignment: usize,
    chroma_sampling: VideoChromaSampling,
    frame_pool: &Arc<FrameBufferPool>,
) -> bool {
    match allocate_picture_buffer(
        p.width(),
        p.height(),
        p.bit_depth(),
        chroma_sampling,
        alignment,
        frame_pool,
    ) {
        Some((layout, data)) => {
            p.set_layout(layout);
            p.set_allocator_data(Some(data));
            true
        }
        None => false,
    }
}

/// `ReleaseCustomPicture`: the release callback of the codec library. Does
/// nothing when the picture has no memory.
pub fn release_custom_picture<P: DavXdPicture>(p: &mut P) {
    if let Some(data) = p.take_allocator_data() {
        release_picture_buffer(data);
    }
}

/// The state that the decoders have in common, and the helpers of the C++ base
/// class. The codec hooks are in [`DavXdCodec`].
pub struct DavXdVideoDecoderBase {
    /// Used to report error messages to the client.
    media_log: Box<MediaLog>,
    /// Indicates if the decoder is being wrapped by `OffloadingVideoDecoder`;
    /// controls whether callbacks are bound to the current loop on calls.
    bind_callbacks: bool,
    /// The queue on which bound callbacks run. The C++ code binds them to the
    /// current sequence.
    task_queue: TaskQueue,
    /// "Zero" filled UV data for monochrome images to use since Chromium doesn't
    /// have support for I400P(8|10|12) images.
    fake_uv_data: Option<Arc<[u8]>>,
    /// Current decoder state. Used to ensure methods are called as expected.
    state: DecoderState,
    /// Callback given during `initialize` used for delivering decoded frames.
    output_cb: Option<OutputCb>,
    /// The configuration passed to `initialize`, saved since some fields are
    /// needed to annotate video frames after decoding.
    config: VideoDecoderConfig,
    /// Picture allocation pool. Used instead of the default allocator so that
    /// OOM failures can return an error instead of crashing the tab.
    frame_pool: Option<Arc<FrameBufferPool>>,
    /// More specific error code to surface after an error occurs during
    /// decoding.
    error_status: DecoderStatusCodes,
    /// Since decoders can reorder frames, the HDR metadata from the
    /// `DecoderBuffer` is stored here and associated with the frame's timestamp.
    hdr_metadata_reordering_map: HdrMetadataReorderingMap,
    /// The parser of the AGTM metadata, which Skia has in C++.
    agtm_parser: Box<dyn SkHdrAgtmParser>,
    /// The state of the `kHdrAgtmParseOldSyntax` feature.
    parse_old_syntax: bool,
    /// The command line that decides the thread count. The C++ code reads the
    /// command line of the current process.
    command_line: CommandLine,
}

/// `DavXdVideoDecoderBase::DecoderState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecoderState {
    Uninitialized,
    Normal,
    Error,
}

/// Wraps `callback` so that it runs on `queue` later, as
/// `BindPostTaskToCurrentDefault` does.
fn bind_post_task<A: 'static>(
    queue: &TaskQueue,
    callback: Box<dyn FnOnce(A)>,
) -> Box<dyn FnOnce(A)> {
    let queue = queue.clone();
    Box::new(move |arg: A| {
        let _ = queue.post(move || callback(arg));
    })
}

impl DavXdVideoDecoderBase {
    /// `DavXdVideoDecoderBase::DavXdVideoDecoderBase`. `agtm_parser` and
    /// `parse_old_syntax` are what the C++ code gets from Skia and from the
    /// feature, and `command_line` is the command line of the process.
    pub fn new(
        media_log: Box<MediaLog>,
        offload_state: OffloadState,
        task_queue: TaskQueue,
        agtm_parser: Box<dyn SkHdrAgtmParser>,
        parse_old_syntax: bool,
        command_line: CommandLine,
    ) -> Self {
        Self {
            media_log,
            bind_callbacks: offload_state == OffloadState::Normal,
            task_queue,
            fake_uv_data: None,
            state: DecoderState::Uninitialized,
            output_cb: None,
            config: VideoDecoderConfig::default(),
            frame_pool: None,
            error_status: DecoderStatusCodes::Failed,
            hdr_metadata_reordering_map: HdrMetadataReorderingMap::new(),
            agtm_parser,
            parse_old_syntax,
            command_line,
        }
    }

    /// `DavXdVideoDecoderBase::media_log`.
    pub fn media_log(&self) -> &MediaLog {
        &self.media_log
    }

    /// `DavXdVideoDecoderBase::frame_pool`.
    pub fn frame_pool(&self) -> Option<&Arc<FrameBufferPool>> {
        self.frame_pool.as_ref()
    }

    /// `DavXdVideoDecoderBase::config`.
    pub fn config(&self) -> &VideoDecoderConfig {
        &self.config
    }

    /// `DavXdVideoDecoderBase::SetErrorStatus`.
    pub fn set_error_status(&mut self, status: DecoderStatusCodes) {
        self.error_status = status;
    }

    /// The `bind_callbacks_` part of `Initialize`: the init callback runs on the
    /// queue when the decoder is wrapped by the offloading decoder.
    fn bind_init_cb(&self, init_cb: InitCb) -> InitCb {
        if self.bind_callbacks {
            bind_post_task(&self.task_queue, init_cb)
        } else {
            init_cb
        }
    }

    /// The `bind_callbacks_` part of `Decode`.
    fn bind_decode_cb(&self, decode_cb: DecodeCb) -> DecodeCb {
        if self.bind_callbacks {
            bind_post_task(&self.task_queue, decode_cb)
        } else {
            decode_cb
        }
    }

    /// `DavXdVideoDecoderBase::CloseDecoder`, without the codec part: clears
    /// the reordering state and the state of the decoder.
    fn clear_decoder_state(&mut self) {
        self.hdr_metadata_reordering_map.clear();
        self.state = DecoderState::Uninitialized;
    }

    /// `DavXdVideoDecoderBase::RecordBufferMetadata`: stores the HDR metadata
    /// of the input buffer, to be merged with its picture.
    pub fn record_buffer_metadata(&mut self, buffer: &DecoderBuffer) {
        self.hdr_metadata_reordering_map.insert(buffer);
    }

    /// `DavXdVideoDecoderBase::OutputDecodedPicture`: wraps `pic` in a frame,
    /// applies the HDR and color space metadata, and delivers the frame.
    ///
    /// # Panics
    ///
    /// Panics when the picture has no memory, as the C++ code CHECKs it.
    pub fn output_decoded_picture<P: DavXdPicture>(
        &mut self,
        pic: &P,
        color_space: &VideoColorSpace,
    ) -> bool {
        let mut hdr_metadata = self.config.hdr_metadata().clone();
        for t35 in pic.itut_t35() {
            set_agtm_from_t35_with_country_code(
                &mut hdr_metadata,
                self.agtm_parser.as_ref(),
                self.parse_old_syntax,
                t35.country_code,
                t35.payload,
            );
        }

        let Some(allocator_data) = pic.allocator_data() else {
            panic!("CHECK(allocator_data) failed: the picture has no memory");
        };
        let visible_size = Size::new(pic.width(), pic.height());
        let timestamp = TimeDelta::from_micros(pic.timestamp_micros());
        self.output_picture(
            visible_size,
            pic.bit_depth(),
            timestamp,
            color_space,
            hdr_metadata,
            allocator_data,
        )
    }

    /// `DavXdVideoDecoderBase::OutputPicture`.
    fn output_picture(
        &mut self,
        visible_size: Size,
        bit_depth: i32,
        timestamp: TimeDelta,
        color_space: &VideoColorSpace,
        mut hdr_metadata: HdrMetadata,
        allocator_data: &FrameBufferData,
    ) -> bool {
        self.hdr_metadata_reordering_map
            .merge_and_erase_metadata_for_timestamp(timestamp, &mut hdr_metadata);

        let Some(mut frame) =
            self.bind_image_to_video_frame(&visible_size, bit_depth, timestamp, allocator_data)
        else {
            media_base_s6::media_log!(
                Debug,
                &self.media_log,
                "Failed to produce video frame from decoded picture."
            );
            return false;
        };

        // If the frame doesn't specify a color space, use the container's.
        let mut gfx_cs: ColorSpace = color_space.to_gfx_color_space();
        if !gfx_cs.is_valid() {
            gfx_cs = self.config.color_space_info().to_gfx_color_space();
        }

        // The frame was made just above, so nothing else holds it.
        let Some(frame_mut) = Rc::get_mut(&mut frame) else {
            return false;
        };
        frame_mut.set_color_space(gfx_cs);
        frame_mut.metadata_mut().power_efficient = false;
        frame_mut.set_hdr_metadata(hdr_metadata);

        if let Some(pool) = &self.frame_pool {
            frame.add_destruction_observer(pool.create_frame_callback(&allocator_data.handle));
        }

        if let Some(output_cb) = &self.output_cb {
            output_cb(frame);
        }
        true
    }

    /// `DavXdVideoDecoderBase::BindImageToVideoFrame`: wraps the planes of the
    /// picture in a frame. The frame has its own copy of the pixels, so the
    /// pool buffer can be given back when the picture is released. Returns
    /// `None` when a plane does not fit in the pool buffer, where the C++ code
    /// CHECKs the size of its `first()` span.
    fn bind_image_to_video_frame(
        &mut self,
        visible_size: &Size,
        bit_depth: i32,
        timestamp: TimeDelta,
        fb_data: &FrameBufferData,
    ) -> Option<Rc<VideoFrame>> {
        let pixel_format = to_video_pixel_format(fb_data.chroma_sampling, bit_depth);
        if pixel_format == VideoPixelFormat::Unknown {
            return None;
        }

        let y_plane_height = usize::try_from(visible_size.height()).ok()?;
        let uv_plane_height = usize::try_from(
            VideoFrame::plane_size_in_samples(pixel_format, 1, visible_size).height(),
        )
        .ok()?;

        let needs_fake_uv_planes = fb_data.chroma_sampling == VideoChromaSampling::K400;
        let mut uv_plane_stride = fb_data.uv_stride;
        if needs_fake_uv_planes {
            // UV planes are half the size of the Y plane.
            uv_plane_stride = (fb_data.y_stride / 2 + 1) & !1;
            let size_needed = uv_plane_stride.checked_mul(uv_plane_height)?;

            let stale = match &self.fake_uv_data {
                Some(data) => data.len() != size_needed,
                None => true,
            };
            if stale {
                if bit_depth == 8 {
                    // Creating the bytes with the fill value avoids a second
                    // pass over the memory.
                    // 256 / 2, the middle value of an 8-bit chroma sample.
                    let blank_uv: u8 = 128;
                    self.fake_uv_data = Some(Arc::from(vec![blank_uv; size_needed]));
                } else {
                    debug_assert!(bit_depth == 10 || bit_depth == 12);
                    let blank_uv = u16::try_from((1i32 << bit_depth) / 2).ok()?;
                    let uv16 = RefCountedUV16Data::new(size_needed / 2, blank_uv);
                    self.fake_uv_data = Some(Arc::from(uv16.as_span()));
                }
            }
        }

        let guard = fb_data.handle.data();
        let data: &[u8] = &guard;
        let y_plane = plane_bytes(
            data,
            &fb_data.y_span,
            fb_data.y_stride.checked_mul(y_plane_height)?,
        )?;

        let (u_plane, v_plane): (&[u8], &[u8]) = if needs_fake_uv_planes {
            let fake = self.fake_uv_data.as_deref()?;
            (fake, fake)
        } else {
            let uv_plane_bytes = uv_plane_height.checked_mul(uv_plane_stride)?;
            (
                plane_bytes(data, &fb_data.u_span, uv_plane_bytes)?,
                plane_bytes(data, &fb_data.v_span, uv_plane_bytes)?,
            )
        };

        let visible_rect = Rect::from_size(*visible_size);
        let natural_size: Size = self.config.aspect_ratio().get_natural_size(&visible_rect);
        let frame = VideoFrame::wrap_external_yuv_data(
            pixel_format,
            visible_size,
            &visible_rect,
            &natural_size,
            fb_data.y_stride,
            uv_plane_stride,
            uv_plane_stride,
            y_plane,
            u_plane,
            v_plane,
            timestamp,
        )?;

        // Each frame needs a ref on the fake UV data to keep it alive until done.
        if needs_fake_uv_planes {
            if let Some(fake) = self.fake_uv_data.clone() {
                frame.add_destruction_observer(Box::new(move || drop(fake)));
            }
        }

        Some(frame)
    }
}

/// The bytes of the plane in `span`, the first `len` of them. `None` when the
/// plane is shorter than `len`.
fn plane_bytes<'a>(data: &'a [u8], span: &Range<usize>, len: usize) -> Option<&'a [u8]> {
    if len > span.len() {
        return None;
    }
    let end = span.start.checked_add(len)?;
    data.get(span.start..end)
}

impl Drop for DavXdVideoDecoderBase {
    /// `DavXdVideoDecoderBase::~DavXdVideoDecoderBase`.
    fn drop(&mut self) {
        debug_assert_eq!(self.state, DecoderState::Uninitialized);
        if let Some(pool) = &self.frame_pool {
            pool.shutdown();
        }
    }
}

/// The hooks that the codec libraries implement: the C++ pure virtual methods
/// of `DavXdVideoDecoderBase`. They get the base class, which they use to
/// output pictures and record errors.
pub trait DavXdCodec {
    /// The type of the decoder, for statistics.
    fn get_decoder_type(&self) -> VideoDecoderType;
    /// `GetSupportedCodec`.
    fn get_supported_codec(&self) -> VideoCodec;
    /// `OpenDecoder`.
    fn open_decoder(
        &mut self,
        base: &mut DavXdVideoDecoderBase,
        low_delay: bool,
        n_threads: i32,
    ) -> DecoderStatus;
    /// `CloseCodec`.
    fn close_codec(&mut self);
    /// `FlushCodec`.
    fn flush_codec(&mut self);
    /// `DecodeBuffer`: returns false on an error.
    fn decode_buffer(
        &mut self,
        base: &mut DavXdVideoDecoderBase,
        buffer: Arc<DecoderBuffer>,
    ) -> bool;
}

/// A decoder of the dav1d family: the base class with a codec. Implements
/// [`VideoDecoder`] and [`OffloadableVideoDecoder`].
pub struct DavXdVideoDecoder<C: DavXdCodec> {
    base: DavXdVideoDecoderBase,
    codec: C,
}

impl<C: DavXdCodec> DavXdVideoDecoder<C> {
    /// Makes a decoder from the base class and the codec.
    pub fn new(base: DavXdVideoDecoderBase, codec: C) -> Self {
        Self { base, codec }
    }

    /// `DavXdVideoDecoderBase::CloseDecoder`: releases the codec and clears the
    /// state. The owner calls it when it is dropped, as the C++ destructors of
    /// the decoders do.
    pub fn close_decoder(&mut self) {
        self.codec.close_codec();
        self.base.clear_decoder_state();
    }

    /// The base class.
    pub fn base(&self) -> &DavXdVideoDecoderBase {
        &self.base
    }
}

impl<C: DavXdCodec> Decoder for DavXdVideoDecoder<C> {}

impl<C: DavXdCodec> VideoDecoder for DavXdVideoDecoder<C> {
    /// `DavXdVideoDecoderBase::Initialize`.
    fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        low_delay: bool,
        _cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        _waiting_cb: WaitingCb,
    ) {
        debug_assert!(config.is_valid_config());

        let init_cb = self.base.bind_init_cb(init_cb);
        if config.is_encrypted() {
            init_cb(DecoderStatus::from_code(
                DecoderStatusCodes::UnsupportedEncryptionMode,
            ));
            return;
        }

        if config.codec() != self.codec.get_supported_codec() {
            init_cb(
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedCodec)
                    .with_data("codec", get_codec_name(config.codec())),
            );
            return;
        }

        if self.base.frame_pool.is_none() {
            self.base.frame_pool = Some(FrameBufferPool::new(true));
        }

        // Clear any previously initialized decoder.
        self.close_decoder();

        // Compute the ideal thread count values. They are then clamped based on
        // the maximum number of recommended threads (using the number of
        // processors, etc).
        let (tile_threads, frame_threads) = get_decoder_thread_counts(config.coded_size().height());

        // While dav1d uses a thread pool, preserve the same thread counts we used
        // when tile and frame threads were configured distinctly. It may be
        // possible to lower this after some performance analysis of the new
        // system.
        let n_threads = get_recommended_thread_count(
            &self.base.command_line,
            frame_threads * (tile_threads + 1),
        );

        let status = self
            .codec
            .open_decoder(&mut self.base, low_delay, n_threads);
        if !status.is_ok() {
            init_cb(status);
            return;
        }

        self.base.config = config.clone();
        self.base.state = DecoderState::Normal;
        self.base.output_cb = Some(output_cb);
        init_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok));
    }

    /// `DavXdVideoDecoderBase::Decode`.
    fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        debug_assert!(
            self.base.state != DecoderState::Uninitialized,
            "Called Decode() before successful Initialize()"
        );

        let decode_cb = self.base.bind_decode_cb(decode_cb);

        if self.base.state == DecoderState::Error {
            decode_cb(DecoderStatus::from_code(self.base.error_status));
            return;
        }

        if !self.codec.decode_buffer(&mut self.base, buffer) {
            self.base.state = DecoderState::Error;
            decode_cb(DecoderStatus::from_code(self.base.error_status));
            return;
        }

        // VideoDecoderShim expects |decode_cb| call after |output_cb_|.
        decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok));
    }

    /// `DavXdVideoDecoderBase::Reset`.
    fn reset(&mut self, reset_cb: Box<dyn FnOnce()>) {
        debug_assert!(self.base.state != DecoderState::Uninitialized);
        self.codec.flush_codec();
        self.base.state = DecoderState::Normal;
        self.base.hdr_metadata_reordering_map.clear();
        self.base.error_status = DecoderStatusCodes::Failed;

        if self.base.bind_callbacks {
            let _ = self.base.task_queue.post(reset_cb);
        } else {
            reset_cb();
        }
    }

    fn get_decoder_type(&self) -> VideoDecoderType {
        self.codec.get_decoder_type()
    }
}

impl<C: DavXdCodec> OffloadableVideoDecoder for DavXdVideoDecoder<C> {
    /// `DavXdVideoDecoderBase::Detach`. Even though all resolutions are
    /// offloaded, this may be called in a transition from clear to encrypted
    /// content, which then fails `initialize` since encrypted content is not
    /// supported by this decoder.
    fn detach(&mut self) {
        debug_assert!(!self.base.bind_callbacks);
        self.close_decoder();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_thread_counts_follow_the_coded_height() {
        assert_eq!(get_decoder_thread_counts(2160), (4, 3));
        assert_eq!(get_decoder_thread_counts(700), (4, 3));
        assert_eq!(get_decoder_thread_counts(699), (3, 2));
        assert_eq!(get_decoder_thread_counts(300), (3, 2));
        assert_eq!(get_decoder_thread_counts(299), (2, 2));
    }

    #[test]
    fn pixel_format_of_chroma_and_bit_depth() {
        assert_eq!(
            to_video_pixel_format(VideoChromaSampling::K400, 8),
            VideoPixelFormat::I420
        );
        assert_eq!(
            to_video_pixel_format(VideoChromaSampling::K420, 10),
            VideoPixelFormat::Yuv420P10
        );
        assert_eq!(
            to_video_pixel_format(VideoChromaSampling::K422, 12),
            VideoPixelFormat::Yuv422P12
        );
        assert_eq!(
            to_video_pixel_format(VideoChromaSampling::K444, 8),
            VideoPixelFormat::I444
        );
        assert_eq!(
            to_video_pixel_format(VideoChromaSampling::K444, 9),
            VideoPixelFormat::Unknown
        );
        assert_eq!(
            to_video_pixel_format(VideoChromaSampling::Unknown, 8),
            VideoPixelFormat::Unknown
        );
    }

    #[test]
    fn decoder_log_text_drops_one_trailing_newline() {
        assert_eq!(decoder_log_text("bad frame\n"), Some("bad frame"));
        assert_eq!(decoder_log_text("bad frame"), Some("bad frame"));
        assert_eq!(decoder_log_text(""), None);
    }

    #[test]
    fn uv16_data_holds_native_endian_values() {
        let uv = RefCountedUV16Data::new(2, 512);
        let expected: Vec<u8> = [512u16, 512u16]
            .iter()
            .flat_map(|v| v.to_ne_bytes())
            .collect();
        assert_eq!(uv.as_span(), expected.as_slice());
    }

    #[test]
    fn picture_planes_are_aligned_and_padded_as_in_c() {
        let pool = FrameBufferPool::new(true);

        // 800x600 8-bit 4:2:0: the aligned width is 896, which is not a multiple
        // of 1024, so the strides are not padded.
        let (layout, data) =
            allocate_picture_buffer(800, 600, 8, VideoChromaSampling::K420, 64, &pool)
                .expect("picture is allocated");
        assert_eq!(layout.strides, [896, 448]);
        let y_offset = layout.planes[0].expect("luma plane");
        assert_eq!(layout.planes[1].map(|u| u > y_offset), Some(true));
        let base = data.handle.data().as_ptr() as usize;
        assert_eq!((base + y_offset) % 64, 0);
        drop(data);

        // A width of 1024 gives a multiple of 1024 bytes, so the stride is
        // padded by the alignment.
        let (layout, data) =
            allocate_picture_buffer(1024, 64, 8, VideoChromaSampling::K420, 64, &pool)
                .expect("picture is allocated");
        assert_eq!(layout.strides, [1024 + 64, 512]);
        drop(data);

        // Monochrome pictures have no chroma planes.
        let (layout, data) =
            allocate_picture_buffer(64, 64, 8, VideoChromaSampling::K400, 64, &pool)
                .expect("picture is allocated");
        assert_eq!(layout.planes[1], None);
        assert_eq!(layout.planes[2], None);
        drop(data);
        pool.shutdown();
    }

    #[test]
    fn picture_allocation_rejects_bad_sizes() {
        let pool = FrameBufferPool::new(true);
        assert!(allocate_picture_buffer(0, 64, 8, VideoChromaSampling::K420, 64, &pool).is_none());
        assert!(allocate_picture_buffer(64, -1, 8, VideoChromaSampling::K420, 64, &pool).is_none());
        assert!(
            allocate_picture_buffer(64, 64, 8, VideoChromaSampling::Unknown, 64, &pool).is_none()
        );
        pool.shutdown();
    }
}
