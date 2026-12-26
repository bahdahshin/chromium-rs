// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_frame.h` and `media/base/video_frame.cc`.
//!
//! Pixel memory is owned by the frame in one `Vec<u8>`. The C++ frame can
//! also point at memory it does not own; here `WrapExternal*` copies the
//! caller's bytes into the frame, because a Rust frame that is shared between
//! threads cannot hold a borrowed slice. Frames that wrap another frame read
//! its pixels through that frame. Writes through a wrapping frame are not
//! supported, since the pixels are shared behind an `Rc`.

use std::fmt::Write as _;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use chromium_base::time::TimeDelta;
use chromium_base::token::UnguessableToken;
use components_viz_s1::shared_image_format::{
    MultiPlaneFormat, SharedImageFormat, SinglePlaneFormat,
};
use gpu_command_buffer_client_s1::client_shared_image::ClientSharedImage;
use gpu_command_buffer_client_s1::sync_token::SyncToken;
use media_base_s1::limits;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s3::color_plane_layout::ColorPlaneLayout;
use media_base_s3::video_frame_layout::VideoFrameLayout;
use media_base_s3::video_frame_metadata::VideoFrameMetadata;
use media_base_s4::video_types::{self, VideoPixelFormat};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::native_pixmap_handle::NativePixmapHandle;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::gpu_memory_buffer_handle::{GpuMemoryBufferHandle, GpuMemoryBufferType};
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// `VideoFrame::kFrameAddressAlignment`: the alignment of each plane's address
/// and of each plane's stride when allocating frames.
pub const FRAME_ADDRESS_ALIGNMENT: usize = VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT;

/// `VideoFrame::kMaxPlanes`.
pub const MAX_PLANES: usize = 4;

/// `VideoFrame::Plane`. The C++ enum has aliases with the same value, so the
/// indices are constants here.
pub struct Plane;

impl Plane {
    /// `kY`, also `kARGB`.
    pub const Y: usize = 0;
    /// `kARGB`.
    pub const ARGB: usize = 0;
    /// `kU`, also `kUV`.
    pub const U: usize = 1;
    /// `kUV`.
    pub const UV: usize = 1;
    /// `kV`, also `kATriPlanar`.
    pub const V: usize = 2;
    /// `kATriPlanar`.
    pub const A_TRI_PLANAR: usize = 2;
    /// `kA`.
    pub const A: usize = 3;
}

/// `VideoFrame::StorageType`: how the pixels of a frame are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageType {
    /// `STORAGE_UNKNOWN`.
    Unknown = 0,
    /// `STORAGE_OPAQUE`: the pixel layout is not known.
    Opaque = 1,
    /// `STORAGE_UNOWNED_MEMORY`: external memory, not owned by the frame.
    UnownedMemory = 2,
    /// `STORAGE_OWNED_MEMORY`: the frame allocated its own buffer.
    OwnedMemory = 3,
    /// `STORAGE_SHMEM`: backed by read-only shared memory.
    Shmem = 4,
    /// `STORAGE_DMABUFS`: each plane is stored in a DMA buffer.
    Dmabufs = 5,
    /// `STORAGE_MAPPABLE_SHARED_IMAGE`.
    MappableSharedImage = 6,
}

/// `VideoFrame::FrameControlType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameControlType {
    /// `kNone`: an ordinary frame.
    None,
    /// `kEos`: the end-of-stream frame.
    Eos,
}

/// `VideoFrame::ReleaseMailboxCB`: runs with the release sync token.
pub type ReleaseMailboxCb = Box<dyn FnOnce(&SyncToken) + Send>;

/// `VideoFrame::ReleaseMailboxCBWithLostResource`: runs with the release sync
/// token and whether the shared image resource was lost.
pub type ReleaseMailboxCbWithLostResource = Box<dyn FnOnce(&SyncToken, bool) + Send>;

/// `VideoFrame::SyncTokenClient`: inserts a sync token in the GPU command
/// buffer and waits for one.
pub trait SyncTokenClient {
    /// `GenerateSyncToken`: writes a new sync token into `sync_token`.
    fn generate_sync_token(&mut self, sync_token: &mut SyncToken);
    /// `WaitSyncToken`.
    fn wait_sync_token(&mut self, sync_token: &SyncToken);
}

/// `VideoFrame::ID`: a unique identifier generated when the frame is built.
/// The first ID is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VideoFrameId(u64);

impl VideoFrameId {
    /// `base::IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: u64) -> Self {
        Self(value)
    }

    /// `base::IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> u64 {
        self.0
    }
}

/// `VideoFrame::ID` as the C++ `base::IdTypeU64` alias.
pub type Id = VideoFrameId;

/// `GetNextID()`: a process-wide counter that starts at 1.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn get_next_id() -> VideoFrameId {
    VideoFrameId::from_unsafe_value(NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

/// `Intersection`: `a` intersected with `b`, as an expression.
fn intersection(mut a: Rect, b: &Rect) -> Rect {
    a.intersect(b);
    a
}

/// The part of `crypto::hash::Hasher` that frame hashing uses.
pub trait FrameHasher {
    /// `Hasher::Update`.
    fn update(&mut self, data: &[u8]);
}

/// A SHA-256 hasher that the caller supplies, since the crates do not have one.
pub trait Sha256Hasher: FrameHasher {
    /// A new hasher, as `crypto::hash::Hasher(HashKind::kSha256)`.
    fn new() -> Self
    where
        Self: Sized;

    /// `Hasher::Finish`: the 32-byte digest.
    fn finish(self) -> [u8; 32]
    where
        Self: Sized;
}

/// The range of a plane inside the pixel buffer: (offset, length).
type PlaneRange = (usize, usize);

/// `media::VideoFrame`. Frames are shared with `Rc`, as the C++ class is
/// shared with `scoped_refptr`. `Rc` is used because the shared image type
/// of this workspace is not `Send`.
pub struct VideoFrame {
    layout: VideoFrameLayout,
    wrapped_frame: Option<Rc<VideoFrame>>,
    intermediate_wrapped_frame: Option<Rc<VideoFrame>>,
    storage_type: StorageType,
    visible_rect: Rect,
    natural_size: Size,
    pixels: Vec<u8>,
    plane_ranges: [Option<PlaneRange>; MAX_PLANES],
    acquire_sync_token: Mutex<SyncToken>,
    release_sync_token: Mutex<SyncToken>,
    shared_image_release_cb: Option<ReleaseMailboxCbWithLostResource>,
    lost_shared_image_resource: AtomicBool,
    shared_image: Option<Rc<ClientSharedImage>>,
    dmabuf_fds: Vec<OwnedFd>,
    done_callbacks: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
    timestamp: TimeDelta,
    metadata: VideoFrameMetadata,
    unique_id: VideoFrameId,
    color_space: ColorSpace,
    hdr_metadata: HdrMetadata,
}

// ---------------------------------------------------------------------------
// Helpers from the C++ anonymous namespace and from
// media/base/video_frame_layout.cc. The layout factories belong to that file,
// which is not in this crate's slice, so they are copied here as private
// functions.
// ---------------------------------------------------------------------------

/// `base::bits::AlignUp` for a non-zero power-of-two alignment.
fn align_up(value: usize, alignment: usize) -> usize {
    assert!(alignment > 0, "alignment must be positive");
    let rounded = value.checked_add(alignment - 1).expect("AlignUp overflows");
    rounded / alignment * alignment
}

/// `base::bits::AlignDown` for a non-zero alignment.
fn align_down(value: usize, alignment: usize) -> usize {
    assert!(alignment > 0, "alignment must be positive");
    value / alignment * alignment
}

/// `base::checked_cast<size_t>(int)`: a negative value is a crash.
fn to_usize(value: i32) -> usize {
    usize::try_from(value).expect("checked_cast of a negative size")
}

/// `gfx::Size::GetArea()` as a `size_t`.
fn area_of(size: &Size) -> usize {
    usize::try_from(size.area64()).expect("area fits in usize")
}

/// `VideoFrameLayout::NumPlanes`.
fn num_planes(format: VideoPixelFormat) -> usize {
    use VideoPixelFormat as F;
    match format {
        F::Uyvy
        | F::Yuy2
        | F::Argb
        | F::Bgra
        | F::Xrgb
        | F::Rgb24
        | F::Mjpeg
        | F::Y16
        | F::Abgr
        | F::Xbgr
        | F::Xr30
        | F::Xb30
        | F::Rgbaf16
        | F::Y410
        | F::Y210 => 1,
        F::Nv12 | F::Nv16 | F::Nv21 | F::Nv24 | F::P010Le | F::P210Le | F::P410Le => 2,
        F::I420
        | F::Yv12
        | F::I422
        | F::I444
        | F::Nv12A
        | F::Yuv420P10
        | F::Yuv422P10
        | F::Yuv444P10
        | F::Yuv420P12
        | F::Yuv422P12
        | F::Yuv444P12 => 3,
        F::I420A | F::I422A | F::I444A | F::Yuv420AP10 | F::Yuv422AP10 | F::Yuv444AP10 => 4,
        F::Unknown => 0,
    }
}

/// `VideoFrameLayout::CreatePlanes`.
fn create_planes(
    format: VideoPixelFormat,
    strides: &[usize],
    coded_size: &Size,
) -> Vec<ColorPlaneLayout> {
    let mut planes = Vec::with_capacity(strides.len());
    let mut offset = 0usize;
    for (i, &stride) in strides.iter().enumerate() {
        let rows = VideoFrame::plane_size_in_samples(format, i, coded_size).height();
        let rows = to_usize(rows);
        let size = stride * rows;
        planes.push(ColorPlaneLayout::new(stride, offset, size));
        offset += size;
    }
    planes
}

/// `VideoFrameLayout::Create`.
fn layout_create(format: VideoPixelFormat, coded_size: &Size) -> Option<VideoFrameLayout> {
    layout_create_with_strides(
        format,
        coded_size,
        &vec![0usize; num_planes(format)],
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    )
}

/// `VideoFrameLayout::CreateWithStrides`.
fn layout_create_with_strides(
    format: VideoPixelFormat,
    coded_size: &Size,
    strides: &[usize],
    buffer_addr_align: usize,
    modifier: u64,
) -> Option<VideoFrameLayout> {
    layout_create_with_planes(
        format,
        coded_size,
        create_planes(format, strides, coded_size),
        buffer_addr_align,
        modifier,
    )
}

/// `VideoFrameLayout::CreateWithPlanes`. The C++ version does not validate
/// the plane count, and this one does not either.
fn layout_create_with_planes(
    format: VideoPixelFormat,
    coded_size: &Size,
    planes: Vec<ColorPlaneLayout>,
    buffer_addr_align: usize,
    modifier: u64,
) -> Option<VideoFrameLayout> {
    Some(VideoFrameLayout::from_parts(
        format,
        *coded_size,
        planes,
        false,
        buffer_addr_align,
        modifier,
    ))
}

/// `VideoFrameLayout::FitsInContiguousBufferOfSize`.
fn layout_fits_in_contiguous_buffer_of_size(layout: &VideoFrameLayout, data_size: usize) -> bool {
    if layout.is_multi_planar() {
        return false;
    }
    let planes = layout.planes();
    let format = layout.format();
    // The ChromeOS branch of the C++ code: an MJPEG frame is one plane, and
    // that plane must end inside the data.
    if format == VideoPixelFormat::Mjpeg {
        let [plane] = planes else {
            return false;
        };
        return plane
            .size
            .checked_add(plane.offset)
            .is_some_and(|plane_end| plane_end <= data_size);
    }
    if planes.len() != num_planes(format) {
        return false;
    }
    let num_planes = planes.len();
    assert!(num_planes <= MAX_PLANES, "CHECK_LE(num_planes, kMaxPlanes)");

    // The planes are not guaranteed to be ordered by offset, so check them in
    // offset order.
    let mut sorted: Vec<usize> = (0..num_planes).collect();
    sorted.sort_by_key(|&i| planes[i].offset);

    for &plane_idx in &sorted {
        let plane = &planes[plane_idx];
        if plane.offset > data_size || plane.size > data_size {
            return false;
        }
        // No individual plane should have a size + offset > data_size.
        let Some(plane_end) = plane.size.checked_add(plane.offset) else {
            return false;
        };
        if plane_end > data_size {
            return false;
        }
        let rows = VideoFrame::rows_of(plane_idx, format, layout.coded_size().height());
        if rows > 0 {
            let row_bytes =
                VideoFrame::row_bytes_for(plane_idx, format, layout.coded_size().width());
            if plane.stride < row_bytes {
                return false;
            }
            // Offset + stride * (rows - 1) + row_bytes: the furthest byte that
            // can be read while copying or converting the plane.
            let Some(read_end) = (rows - 1)
                .checked_mul(plane.stride)
                .and_then(|v| v.checked_add(row_bytes))
                .and_then(|v| v.checked_add(plane.offset))
            else {
                return false;
            };
            if read_end > data_size {
                return false;
            }
        }
    }
    true
}

/// `VideoFrame::GetDefaultLayout` (anonymous namespace): a tightly packed
/// layout for `format`, with the planes in the order of the C++ code.
fn get_default_layout(format: VideoPixelFormat, coded_size: &Size) -> Option<VideoFrameLayout> {
    use VideoPixelFormat as F;
    let width = coded_size.width();
    let height = coded_size.height();
    let mut planes: Vec<ColorPlaneLayout>;

    match format {
        F::I420 | F::I420A | F::Yuv420P10 | F::Yuv420P12 | F::Yuv420AP10 => {
            let sample_bytes = VideoFrame::bytes_per_element(format, Plane::Y) as usize;
            let y_stride = to_usize(width) * sample_bytes;
            let y_size = y_stride * to_usize(height);
            let uv_width = (width + 1) / 2;
            let uv_height = (height + 1) / 2;
            let uv_stride = to_usize(uv_width) * sample_bytes;
            let uv_size = uv_stride * to_usize(uv_height);
            planes = vec![
                ColorPlaneLayout::new(y_stride, 0, y_size),
                ColorPlaneLayout::new(uv_stride, y_size, uv_size),
                ColorPlaneLayout::new(uv_stride, y_size + uv_size, uv_size),
            ];
            if format == F::I420A || format == F::Yuv420AP10 {
                planes.push(ColorPlaneLayout::new(
                    y_stride,
                    y_size + uv_size * 2,
                    y_size,
                ));
            }
        }
        F::I422 | F::I422A | F::Yuv422P10 | F::Yuv422P12 | F::Yuv422AP10 => {
            let sample_bytes = VideoFrame::bytes_per_element(format, Plane::Y) as usize;
            let y_stride = to_usize(width) * sample_bytes;
            let y_size = y_stride * to_usize(height);
            let uv_width = (width + 1) / 2;
            let uv_stride = to_usize(uv_width) * sample_bytes;
            let uv_size = uv_stride * to_usize(height);
            planes = vec![
                ColorPlaneLayout::new(y_stride, 0, y_size),
                ColorPlaneLayout::new(uv_stride, y_size, uv_size),
                ColorPlaneLayout::new(uv_stride, y_size + uv_size, uv_size),
            ];
            if format == F::I422A || format == F::Yuv422AP10 {
                planes.push(ColorPlaneLayout::new(
                    y_stride,
                    y_size + uv_size * 2,
                    y_size,
                ));
            }
        }
        F::I444 | F::I444A | F::Yuv444P10 | F::Yuv444P12 | F::Yuv444AP10 => {
            let sample_bytes = VideoFrame::bytes_per_element(format, Plane::Y) as usize;
            let stride = to_usize(width) * sample_bytes;
            let plane_size = stride * to_usize(height);
            planes = vec![
                ColorPlaneLayout::new(stride, 0, plane_size),
                ColorPlaneLayout::new(stride, plane_size, plane_size),
                ColorPlaneLayout::new(stride, plane_size * 2, plane_size),
            ];
            if format == F::I444A || format == F::Yuv444AP10 {
                planes.push(ColorPlaneLayout::new(stride, plane_size * 3, plane_size));
            }
        }
        F::Y16 => {
            planes = vec![ColorPlaneLayout::new(
                to_usize(width) * 2,
                0,
                area_of(coded_size) * 2,
            )];
        }
        F::Argb | F::Xrgb | F::Abgr | F::Xbgr | F::Y410 | F::Y210 => {
            planes = vec![ColorPlaneLayout::new(
                to_usize(width) * 4,
                0,
                area_of(coded_size) * 4,
            )];
        }
        F::Nv12 | F::Nv12A | F::Nv16 | F::Nv24 | F::P010Le | F::P210Le | F::P410Le => {
            let is_420 = format == F::Nv12 || format == F::Nv12A || format == F::P010Le;
            let is_444 = format == F::Nv24 || format == F::P410Le;
            let sample_bytes = VideoFrame::bytes_per_element(format, Plane::Y) as usize;
            let y_stride = to_usize(width) * sample_bytes;
            let y_size = y_stride * to_usize(height);
            let uv_width = if is_444 { width } else { (width + 1) / 2 };
            let uv_height = if is_420 { (height + 1) / 2 } else { height };
            let uv_stride = to_usize(uv_width) * sample_bytes * 2;
            let uv_size = uv_stride * to_usize(uv_height);
            planes = vec![
                ColorPlaneLayout::new(y_stride, 0, y_size),
                ColorPlaneLayout::new(uv_stride, y_size, uv_size),
            ];
            if format == F::Nv12A {
                planes.push(ColorPlaneLayout::new(y_stride, y_size + uv_size, y_size));
            }
        }
        _ => {
            // DLOG(ERROR) << "Unsupported pixel format": the C++ returns no layout.
            return None;
        }
    }

    layout_create_with_planes(
        format,
        coded_size,
        planes,
        VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
        VideoFrameLayout::NO_MODIFIER,
    )
}

/// `AreValidPixelFormatsForWrap`: `source` can be wrapped as `target`.
fn are_valid_pixel_formats_for_wrap(source: VideoPixelFormat, target: VideoPixelFormat) -> bool {
    use VideoPixelFormat as F;
    source == target
        || (source == F::I420A && target == F::I420)
        || (source == F::I422A && target == F::I422)
        || (source == F::I444A && target == F::I444)
        || (source == F::Yuv420AP10 && target == F::Yuv420P10)
        || (source == F::Yuv422AP10 && target == F::Yuv422P10)
        || (source == F::Yuv444AP10 && target == F::Yuv444P10)
        || (source == F::Argb && target == F::Xrgb)
        || (source == F::Abgr && target == F::Xbgr)
}

/// `media::IsYuvPlanar` as used by the wrap functions.
/// `media::SharedImageFormatToVideoPixelFormat` (`media/base/format_utils.cc`,
/// which is not in this crate's slice). `None` for a format with no pixel
/// format.
pub fn shared_image_format_to_video_pixel_format(
    format: SharedImageFormat,
) -> Option<VideoPixelFormat> {
    use VideoPixelFormat as F;
    let single = |a: SharedImageFormat| format == a;
    if single(SinglePlaneFormat::BGRX_8888) {
        Some(F::Xrgb)
    } else if single(SinglePlaneFormat::BGRA_8888) {
        Some(F::Argb)
    } else if single(SinglePlaneFormat::RGBX_8888) {
        Some(F::Xbgr)
    } else if single(SinglePlaneFormat::RGBA_8888) {
        Some(F::Abgr)
    } else if single(SinglePlaneFormat::RGBA_1010102) {
        Some(F::Xb30)
    } else if single(SinglePlaneFormat::BGRA_1010102) {
        Some(F::Xr30)
    } else if single(SinglePlaneFormat::RGBA_F16) {
        Some(F::Rgbaf16)
    } else if single(SinglePlaneFormat::Y410) {
        Some(F::Y410)
    } else if single(SinglePlaneFormat::Y210) {
        Some(F::Y210)
    } else if single(MultiPlaneFormat::I420) {
        Some(F::I420)
    } else if single(MultiPlaneFormat::I420A) {
        Some(F::I420A)
    } else if single(MultiPlaneFormat::YV12) {
        Some(F::Yv12)
    } else if single(MultiPlaneFormat::NV12) {
        Some(F::Nv12)
    } else if single(MultiPlaneFormat::NV16) {
        Some(F::Nv16)
    } else if single(MultiPlaneFormat::NV24) {
        Some(F::Nv24)
    } else if single(MultiPlaneFormat::NV12A) {
        Some(F::Nv12A)
    } else if single(MultiPlaneFormat::P010) {
        Some(F::P010Le)
    } else if single(MultiPlaneFormat::P210) {
        Some(F::P210Le)
    } else if single(MultiPlaneFormat::P410) {
        Some(F::P410Le)
    } else {
        None
    }
}

/// `media::VideoPixelFormatToSharedImageFormat` (`media/base/format_utils.cc`).
/// `None` for a pixel format with no shared image format.
pub fn video_pixel_format_to_shared_image_format(
    pixel_format: VideoPixelFormat,
) -> Option<SharedImageFormat> {
    use VideoPixelFormat as F;
    Some(match pixel_format {
        F::Argb => SinglePlaneFormat::BGRA_8888,
        F::Xrgb => SinglePlaneFormat::BGRX_8888,
        F::Abgr => SinglePlaneFormat::RGBA_8888,
        F::Xbgr => SinglePlaneFormat::RGBX_8888,
        F::Xb30 => SinglePlaneFormat::RGBA_1010102,
        F::Xr30 => SinglePlaneFormat::BGRA_1010102,
        F::Rgbaf16 => SinglePlaneFormat::RGBA_F16,
        F::Y410 => SinglePlaneFormat::Y410,
        F::Y210 => SinglePlaneFormat::Y210,
        F::Yv12 => MultiPlaneFormat::YV12,
        F::Nv12 => MultiPlaneFormat::NV12,
        F::Nv16 => MultiPlaneFormat::NV16,
        F::Nv24 => MultiPlaneFormat::NV24,
        F::Nv12A => MultiPlaneFormat::NV12A,
        F::P010Le => MultiPlaneFormat::P010,
        F::P210Le => MultiPlaneFormat::P210,
        F::P410Le => MultiPlaneFormat::P410,
        F::I420 => MultiPlaneFormat::I420,
        F::I420A => MultiPlaneFormat::I420A,
        _ => return None,
    })
}

fn is_yuv_planar(format: VideoPixelFormat) -> bool {
    video_types::is_yuv_planar(format)
}

impl VideoFrame {
    // -----------------------------------------------------------------------
    // Construction.
    // -----------------------------------------------------------------------

    /// The constructor of the C++ class. Clients use the static factories,
    /// which return `Rc<VideoFrame>`.
    ///
    /// # Panics
    ///
    /// If the configuration is not valid (`CHECK` in the C++ code).
    pub fn new(
        layout: VideoFrameLayout,
        storage_type: StorageType,
        visible_rect: Rect,
        natural_size: Size,
        timestamp: TimeDelta,
    ) -> Self {
        Self::new_with_frame_control(
            layout,
            storage_type,
            visible_rect,
            natural_size,
            timestamp,
            FrameControlType::None,
        )
    }

    /// The constructor of the C++ class with a `FrameControlType`.
    ///
    /// # Panics
    ///
    /// If the configuration is not valid (`CHECK` in the C++ code).
    pub fn new_with_frame_control(
        layout: VideoFrameLayout,
        storage_type: StorageType,
        visible_rect: Rect,
        natural_size: Size,
        timestamp: TimeDelta,
        frame_control_type: FrameControlType,
    ) -> Self {
        let clipped = intersection(visible_rect, &Rect::from_size(*layout.coded_size()));
        let format = layout.format();
        let coded_size = *layout.coded_size();
        assert!(
            Self::is_valid_config_internal(
                format,
                frame_control_type,
                &coded_size,
                &clipped,
                &natural_size
            ),
            "invalid VideoFrame configuration"
        );
        debug_assert!(
            clipped == visible_rect,
            "visible_rect {visible_rect:?} exceeds coded_size {coded_size:?}"
        );
        Self {
            layout,
            wrapped_frame: None,
            intermediate_wrapped_frame: None,
            storage_type,
            visible_rect: clipped,
            natural_size,
            pixels: Vec::new(),
            plane_ranges: [None; MAX_PLANES],
            acquire_sync_token: Mutex::new(SyncToken::default()),
            release_sync_token: Mutex::new(SyncToken::default()),
            shared_image_release_cb: None,
            lost_shared_image_resource: AtomicBool::new(false),
            shared_image: None,
            dmabuf_fds: Vec::new(),
            done_callbacks: Mutex::new(Vec::new()),
            timestamp,
            metadata: VideoFrameMetadata::default(),
            unique_id: get_next_id(),
            color_space: ColorSpace::default(),
            hdr_metadata: HdrMetadata::default(),
        }
    }

    // -----------------------------------------------------------------------
    // Validity checks.
    // -----------------------------------------------------------------------

    /// `VideoFrame::IsValidSize`.
    pub fn is_valid_size(coded_size: &Size, visible_rect: &Rect, natural_size: &Size) -> bool {
        Self::is_valid_coded_size(coded_size)
            && Self::is_valid_coded_size(natural_size)
            && !(visible_rect.x() < 0
                || visible_rect.y() < 0
                || visible_rect.right() > coded_size.width()
                || visible_rect.bottom() > coded_size.height())
    }

    /// `VideoFrame::IsValidCodedSize`.
    pub fn is_valid_coded_size(size: &Size) -> bool {
        let size_area = size.get_checked_area().unwrap_or(i32::MAX);
        size_area <= limits::MAX_CANVAS
            && size.width() <= limits::MAX_DIMENSION
            && size.height() <= limits::MAX_DIMENSION
    }

    /// `VideoFrame::IsValidConfig`.
    pub fn is_valid_config(
        format: VideoPixelFormat,
        _storage_type: StorageType,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
    ) -> bool {
        Self::is_valid_config_internal(
            format,
            FrameControlType::None,
            coded_size,
            visible_rect,
            natural_size,
        )
    }

    /// `VideoFrame::IsValidConfigInternal`.
    fn is_valid_config_internal(
        format: VideoPixelFormat,
        frame_control_type: FrameControlType,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
    ) -> bool {
        // Check maximum limits for all formats.
        if !Self::is_valid_size(coded_size, visible_rect, natural_size) {
            return false;
        }
        match frame_control_type {
            FrameControlType::None => {
                // Check that software-allocated buffer formats are not empty.
                !coded_size.is_empty() && !visible_rect.is_empty() && !natural_size.is_empty()
            }
            FrameControlType::Eos => {
                debug_assert!(format == VideoPixelFormat::Unknown);
                coded_size.is_empty() && visible_rect.is_empty() && natural_size.is_empty()
            }
        }
    }

    /// `VideoFrame::CreateFullySpecifiedLayoutWithStrides`.
    pub fn create_fully_specified_layout_with_strides(
        format: VideoPixelFormat,
        coded_size: &Size,
    ) -> Option<VideoFrameLayout> {
        let new_coded_size = Self::determine_aligned_size(format, coded_size);
        let strides = Self::compute_strides(format, &new_coded_size);
        let layout = layout_create_with_strides(
            format,
            &new_coded_size,
            &strides,
            VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
            VideoFrameLayout::NO_MODIFIER,
        )?;
        // Fill in the offsets as well, since WrapExternalDataWithLayout() uses
        // them to figure out where the data is.
        let plane_sizes = Self::calculate_plane_size_of(&layout);
        let mut offset = 0usize;
        let mut new_planes = Vec::with_capacity(plane_sizes.len());
        for (plane, &size) in plane_sizes.iter().enumerate() {
            new_planes.push(ColorPlaneLayout::new(
                layout.planes()[plane].stride,
                offset,
                size,
            ));
            offset += size;
        }
        layout_create_with_planes(
            format,
            &new_coded_size,
            new_planes,
            VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
            VideoFrameLayout::NO_MODIFIER,
        )
    }

    // -----------------------------------------------------------------------
    // Factories.
    // -----------------------------------------------------------------------

    /// `VideoFrame::CreateFrame`: a frame in system memory with allocated but
    /// not initialized buffers.
    pub fn create_frame(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        Self::create_frame_internal(
            format,
            coded_size,
            visible_rect,
            natural_size,
            timestamp,
            false,
        )
    }

    /// `VideoFrame::CreateVideoHoleFrame`, used by Chromecast only.
    pub fn create_video_hole_frame(
        overlay_plane_id: &UnguessableToken,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        Self::wrap_tracking_token(
            VideoPixelFormat::Unknown,
            overlay_plane_id,
            natural_size,
            &Rect::from_size(*natural_size),
            natural_size,
            timestamp,
        )
    }

    /// `VideoFrame::WrapTrackingToken`: a frame with no valid video content.
    /// The token is stored in the metadata, and the storage type is
    /// `Opaque`.
    pub fn wrap_tracking_token(
        format: VideoPixelFormat,
        tracking_token: &UnguessableToken,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let Some(layout) = layout_create(format, coded_size) else {
            // DLOG(ERROR) << "Invalid layout.";
            return None;
        };
        if !Self::is_valid_config(
            format,
            StorageType::Opaque,
            coded_size,
            visible_rect,
            natural_size,
        ) {
            return None;
        }
        let mut frame = Self::new(
            layout,
            StorageType::Opaque,
            *visible_rect,
            *natural_size,
            timestamp,
        );
        frame.metadata.tracking_token = Some(*tracking_token);
        Some(Rc::new(frame))
    }

    /// `VideoFrame::CreateZeroInitializedFrame`.
    pub fn create_zero_initialized_frame(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        Self::create_frame_internal(
            format,
            coded_size,
            visible_rect,
            natural_size,
            timestamp,
            true,
        )
    }

    /// `VideoFrame::CreateFrameInternal`: aligns the coded size and creates a
    /// frame with strides for it.
    fn create_frame_internal(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
        zero_initialize_memory: bool,
    ) -> Option<Rc<VideoFrame>> {
        // Since we allocate the memory ourselves, the requested coded size can
        // be padded to sample boundaries.
        let new_coded_size = Self::determine_aligned_size(format, coded_size);
        let strides = Self::compute_strides(format, &new_coded_size);
        let layout = layout_create_with_strides(
            format,
            &new_coded_size,
            &strides,
            VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
            VideoFrameLayout::NO_MODIFIER,
        )?;
        Self::create_frame_with_layout(
            &layout,
            visible_rect,
            natural_size,
            timestamp,
            zero_initialize_memory,
        )
    }

    /// `VideoFrame::CreateFrameWithLayout`.
    pub fn create_frame_with_layout(
        layout: &VideoFrameLayout,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
        zero_initialize_memory: bool,
    ) -> Option<Rc<VideoFrame>> {
        let storage = StorageType::OwnedMemory;
        if !Self::is_valid_config(
            layout.format(),
            storage,
            layout.coded_size(),
            visible_rect,
            natural_size,
        ) {
            return None;
        }
        let mut frame = Self::new(
            layout.clone(),
            storage,
            *visible_rect,
            *natural_size,
            timestamp,
        );
        if !frame.allocate_memory(zero_initialize_memory) {
            return None;
        }
        Some(Rc::new(frame))
    }

    /// `VideoFrame::WrapExternalData`: copies `data` into the frame, laid out
    /// with the default layout for `format`.
    pub fn wrap_external_data(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        data: &[u8],
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let layout = get_default_layout(format, coded_size)?;
        Self::wrap_external_data_with_layout(&layout, visible_rect, natural_size, data, timestamp)
    }

    /// `VideoFrame::WrapExternalDataWithLayout`.
    pub fn wrap_external_data_with_layout(
        layout: &VideoFrameLayout,
        visible_rect: &Rect,
        natural_size: &Size,
        data: &[u8],
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let storage_type = StorageType::UnownedMemory;
        if !Self::is_valid_config(
            layout.format(),
            storage_type,
            layout.coded_size(),
            visible_rect,
            natural_size,
        ) || !layout_fits_in_contiguous_buffer_of_size(layout, data.len())
        {
            return None;
        }
        let mut frame = Self::new(
            layout.clone(),
            storage_type,
            *visible_rect,
            *natural_size,
            timestamp,
        );
        for (i, plane) in layout.planes().iter().enumerate() {
            let slice = &data[plane.offset..plane.offset + plane.size];
            frame.store_plane(i, slice);
        }
        Some(Rc::new(frame))
    }

    /// `VideoFrame::WrapExternalYuvData` for three planes with separate
    /// strides.
    #[allow(clippy::too_many_arguments)]
    pub fn wrap_external_yuv_data(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        y_stride: usize,
        u_stride: usize,
        v_stride: usize,
        y_data: &[u8],
        u_data: &[u8],
        v_data: &[u8],
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let storage = StorageType::UnownedMemory;
        if !Self::is_valid_config(format, storage, coded_size, visible_rect, natural_size) {
            return None;
        }
        if !is_yuv_planar(format) {
            return None;
        }
        let layout = layout_create_with_strides(
            format,
            coded_size,
            &[y_stride, u_stride, v_stride],
            VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
            VideoFrameLayout::NO_MODIFIER,
        )?;
        let mut frame = Self::new(layout, storage, *visible_rect, *natural_size, timestamp);
        let data = [y_data, u_data, v_data];
        for (plane, bytes) in data.iter().enumerate().take(num_planes(format)) {
            frame.store_plane(plane, bytes);
        }
        Some(Rc::new(frame))
    }

    /// `VideoFrame::WrapExternalYuvDataWithLayout`.
    pub fn wrap_external_yuv_data_with_layout(
        layout: &VideoFrameLayout,
        visible_rect: &Rect,
        natural_size: &Size,
        y_data: &[u8],
        u_data: &[u8],
        v_data: &[u8],
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let storage = StorageType::UnownedMemory;
        let format = layout.format();
        if !Self::is_valid_config(
            format,
            storage,
            layout.coded_size(),
            visible_rect,
            natural_size,
        ) {
            return None;
        }
        if !is_yuv_planar(format) || num_planes(format) > 3 {
            return None;
        }
        let mut frame = Self::new(
            layout.clone(),
            storage,
            *visible_rect,
            *natural_size,
            timestamp,
        );
        let data = [y_data, u_data, v_data];
        for (plane, bytes) in data.iter().enumerate().take(num_planes(format)) {
            frame.store_plane(plane, bytes);
        }
        Some(Rc::new(frame))
    }

    /// `VideoFrame::WrapExternalYuvaData`: four planes with separate strides.
    #[allow(clippy::too_many_arguments)]
    pub fn wrap_external_yuva_data(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        y_stride: usize,
        u_stride: usize,
        v_stride: usize,
        a_stride: usize,
        y_data: &[u8],
        u_data: &[u8],
        v_data: &[u8],
        a_data: &[u8],
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let storage = StorageType::UnownedMemory;
        if !Self::is_valid_config(format, storage, coded_size, visible_rect, natural_size) {
            return None;
        }
        if num_planes(format) != 4 {
            return None;
        }
        let layout = layout_create_with_strides(
            format,
            coded_size,
            &[y_stride, u_stride, v_stride, a_stride],
            VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
            VideoFrameLayout::NO_MODIFIER,
        )?;
        let mut frame = Self::new(layout, storage, *visible_rect, *natural_size, timestamp);
        let data = [y_data, u_data, v_data, a_data];
        for (plane, bytes) in data.iter().enumerate().take(num_planes(format)) {
            frame.store_plane(plane, bytes);
        }
        Some(Rc::new(frame))
    }

    /// `VideoFrame::WrapExternalYuvData` for NV12-style data: two planes.
    #[allow(clippy::too_many_arguments)]
    pub fn wrap_external_yuv_data_nv12(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        y_stride: usize,
        uv_stride: usize,
        y_data: &[u8],
        uv_data: &[u8],
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let storage = StorageType::UnownedMemory;
        if !Self::is_valid_config(format, storage, coded_size, visible_rect, natural_size) {
            return None;
        }
        if num_planes(format) != 2 {
            return None;
        }
        let layout = layout_create_with_strides(
            format,
            coded_size,
            &[y_stride, uv_stride],
            VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
            VideoFrameLayout::NO_MODIFIER,
        )?;
        let mut frame = Self::new(layout, storage, *visible_rect, *natural_size, timestamp);
        let data = [y_data, uv_data];
        for (plane, bytes) in data.iter().enumerate().take(num_planes(format)) {
            frame.store_plane(plane, bytes);
        }
        Some(Rc::new(frame))
    }

    /// `VideoFrame::WrapExternalDmabufs`. The frame takes ownership of the
    /// file descriptors and closes them when it is dropped.
    pub fn wrap_external_dmabufs(
        layout: &VideoFrameLayout,
        visible_rect: &Rect,
        natural_size: &Size,
        dmabuf_fds: Vec<OwnedFd>,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let storage = StorageType::Dmabufs;
        let format = layout.format();
        let coded_size = layout.coded_size();
        if !Self::is_valid_config(format, storage, coded_size, visible_rect, natural_size) {
            return None;
        }
        if dmabuf_fds.is_empty() || dmabuf_fds.len() > num_planes(format) {
            return None;
        }
        let mut frame = Self::new(
            layout.clone(),
            storage,
            *visible_rect,
            *natural_size,
            timestamp,
        );
        frame.shared_image_release_cb = None;
        frame.dmabuf_fds = dmabuf_fds;
        debug_assert!(frame.has_dma_bufs());
        Some(Rc::new(frame))
    }

    /// `VideoFrame::CreateFrameForNativeTexturesInternal`: a frame without
    /// pixel memory, whose pixels are in a shared image.
    fn create_frame_for_native_textures_internal(
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<VideoFrame> {
        use VideoPixelFormat as F;
        let supported = matches!(
            format,
            F::Argb
                | F::Xrgb
                | F::Nv12
                | F::Nv16
                | F::Nv24
                | F::Nv12A
                | F::I420
                | F::Abgr
                | F::Xbgr
                | F::Xr30
                | F::Xb30
                | F::P010Le
                | F::P210Le
                | F::P410Le
                | F::Rgbaf16
                | F::Yv12
                | F::Bgra
                | F::Y410
                | F::Y210
        );
        if !supported {
            return None;
        }
        let storage = StorageType::Opaque;
        if !Self::is_valid_config(format, storage, coded_size, visible_rect, natural_size) {
            return None;
        }
        let layout = layout_create(format, coded_size)?;
        Some(Self::new(
            layout,
            storage,
            *visible_rect,
            *natural_size,
            timestamp,
        ))
    }

    /// `VideoFrame::WrapSharedImage`: a frame whose pixels are in `shared_image`.
    ///
    /// The frame keeps `shared_image`. The C++ code does this only when the
    /// feature `kVideoFrameRetainSharedImageOwnership` is on, which it is by
    /// default; the other branch (`MakeUnowned`) needs a mappable buffer
    /// factory, which this function does not take, so it is not ported.
    ///
    /// The C++ code also compares `format` with the format of `shared_image`
    /// and only logs a mismatch: the check that would dump it is commented out
    /// in the C++ code, so no check is made here.
    pub fn wrap_shared_image(
        format: VideoPixelFormat,
        shared_image: Rc<ClientSharedImage>,
        sync_token: SyncToken,
        shared_image_release_cb: Option<ReleaseMailboxCb>,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let coded_size = shared_image.size();
        let mut frame = Self::create_frame_for_native_textures_internal(
            format,
            &coded_size,
            visible_rect,
            natural_size,
            timestamp,
        )?;
        *lock(&frame.acquire_sync_token) = sync_token;
        frame.set_color_space(*shared_image.color_space());
        frame.shared_image = Some(shared_image);
        if let Some(release_cb) = shared_image_release_cb {
            frame.set_release_mailbox_cb(release_cb);
        }
        Some(Rc::new(frame))
    }

    /// `VideoFrame::WrapMappableSharedImage`: a frame over a mappable shared
    /// image. The plane layout comes from the strides of the shared image, or
    /// from its native pixmap handle when the buffer is a native pixmap.
    ///
    /// The auxiliary-plane branch is taken as if `kVideoFrameAuxiliaryPixmapPlanes`
    /// were on, which the C++ code enables by default on Linux.
    pub fn wrap_mappable_shared_image(
        shared_image: Rc<ClientSharedImage>,
        sync_token: SyncToken,
        shared_image_release_cb: Option<ReleaseMailboxCb>,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let si_format = shared_image.format();
        let format = shared_image_format_to_video_pixel_format(si_format)?;
        let storage = StorageType::MappableSharedImage;
        let coded_size = shared_image.size();
        if !Self::is_valid_config(format, storage, &coded_size, visible_rect, natural_size) {
            return None;
        }

        let num_planes = usize::try_from(si_format.number_of_planes()).unwrap_or(0);
        let mut planes: Vec<ColorPlaneLayout> = Vec::with_capacity(num_planes);
        for plane in 0..num_planes {
            let stride = shared_image.get_stride_for_video_frame(plane as u32);
            let plane_size = Self::plane_size_in_samples(format, plane, &coded_size);
            // The C++ arithmetic is on size_t, so it wraps; the wrapping
            // operations do the same.
            let rows = (plane_size.height() as usize).wrapping_sub(1);
            let row_bytes = (plane_size.width() as usize)
                .wrapping_mul(Self::bytes_per_element(format, plane) as usize);
            let size = rows.wrapping_mul(stride).wrapping_add(row_bytes);
            planes.push(ColorPlaneLayout::new(stride, 0, size));
        }

        let mut modifier = NativePixmapHandle::NO_MODIFIER;
        if shared_image.get_gpu_memory_buffer_type() == GpuMemoryBufferType::NativePixmap {
            let gmb_handle = shared_image.clone_gpu_memory_buffer_handle();
            if gmb_handle.is_null() {
                return None;
            }
            let pixmap = gmb_handle.native_pixmap_handle()?;
            if pixmap.planes.is_empty() {
                return None;
            }
            // Buffers with a format modifier may have auxiliary planes after
            // the format's planes, e.g. for compression metadata. They are not
            // part of the layout.
            let has_auxiliary_planes = pixmap.planes.len() > num_planes
                && pixmap.modifier != NativePixmapHandle::NO_MODIFIER
                && pixmap.modifier != NativePixmapHandle::LINEAR_MODIFIER;
            if pixmap.planes.len() != num_planes && !has_auxiliary_planes {
                return None;
            }
            for (i, plane_layout) in planes.iter_mut().enumerate() {
                let plane = pixmap.planes.get(i)?;
                *plane_layout = ColorPlaneLayout::new(
                    plane.stride as usize,
                    plane.offset as usize,
                    plane.size as usize,
                );
            }
            modifier = pixmap.modifier;
        }

        let layout = layout_create_with_planes(
            format,
            &coded_size,
            planes,
            VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
            modifier,
        )?;
        let mut frame = Self::new(layout, storage, *visible_rect, *natural_size, timestamp);
        if let Some(release_cb) = shared_image_release_cb {
            frame.set_release_mailbox_cb(release_cb);
        }
        *lock(&frame.acquire_sync_token) = sync_token;
        // The C++ code cannot make an unowned copy of a mappable shared image,
        // because it owns a mappable buffer, so it keeps the shared image.
        frame.set_color_space(*shared_image.color_space());
        frame.shared_image = Some(shared_image);
        Some(Rc::new(frame))
    }

    /// `VideoFrame::HasNativeMappableSharedImage`.
    ///
    /// # Panics
    ///
    /// If the frame is a mappable shared image frame without its shared image.
    pub fn has_native_mappable_shared_image(&self) -> bool {
        if let Some(wrapped) = &self.wrapped_frame {
            return wrapped.has_native_mappable_shared_image();
        }
        if self.has_mappable_shared_image() {
            let shared_image = self
                .shared_image
                .as_ref()
                .expect("CHECK(shared_image_) in HasNativeMappableSharedImage");
            return !shared_image.is_shared_memory_for_video_frame();
        }
        false
    }

    /// `VideoFrame::AsyncMappingIsNonBlocking`.
    ///
    /// # Panics
    ///
    /// If the frame is not a mappable shared image frame.
    pub fn async_mapping_is_non_blocking(&self) -> bool {
        if let Some(wrapped) = &self.wrapped_frame {
            return wrapped.async_mapping_is_non_blocking();
        }
        assert!(
            self.has_mappable_shared_image(),
            "CHECK(HasMappableSharedImage())"
        );
        self.shared_image
            .as_ref()
            .expect("CHECK(shared_image_) in AsyncMappingIsNonBlocking")
            .async_mapping_is_non_blocking()
    }

    /// `VideoFrame::GetGpuMemoryBufferHandle`: a copy of the handle of the
    /// buffer behind the shared image, or a null handle.
    ///
    /// # Panics
    ///
    /// If the frame is a mappable shared image frame without its shared image.
    pub fn get_gpu_memory_buffer_handle(&self) -> GpuMemoryBufferHandle {
        if let Some(wrapped) = &self.wrapped_frame {
            return wrapped.get_gpu_memory_buffer_handle();
        }
        if self.has_mappable_shared_image() {
            assert!(self.has_shared_image(), "CHECK(HasSharedImage())");
            return self
                .shared_image
                .as_ref()
                .expect("a frame with a shared image holds one")
                .clone_gpu_memory_buffer_handle();
        }
        GpuMemoryBufferHandle::default()
    }

    /// `VideoFrame::WrapVideoFrame`: a frame that shows `frame` with a new
    /// format, visible rectangle and natural size.
    ///
    /// The C++ code also wraps frames with `STORAGE_SHMEM`. Shared memory
    /// regions are not ported (see the crate documentation), so such a frame
    /// is rejected: this returns `None`, as for any other invalid input.
    pub fn wrap_video_frame(
        frame: Rc<VideoFrame>,
        format: VideoPixelFormat,
        visible_rect: &Rect,
        natural_size: &Size,
    ) -> Option<Rc<VideoFrame>> {
        if frame.storage_type == StorageType::Shmem {
            // Shared memory frames are not supported by this port.
            return None;
        }
        if !are_valid_pixel_formats_for_wrap(frame.format(), format) {
            return None;
        }
        if !Self::is_valid_config(
            format,
            frame.storage_type,
            frame.coded_size(),
            visible_rect,
            natural_size,
        ) {
            return None;
        }
        let new_plane_count = num_planes(format);
        let new_layout = if format == frame.format() {
            frame.layout.clone()
        } else {
            let mut new_planes: Vec<ColorPlaneLayout> = frame.layout.planes().to_vec();
            if new_plane_count > new_planes.len() {
                return None;
            }
            new_planes.truncate(new_plane_count);
            layout_create_with_planes(
                format,
                frame.coded_size(),
                new_planes,
                VideoFrameLayout::BUFFER_ADDRESS_ALIGNMENT,
                VideoFrameLayout::NO_MODIFIER,
            )?
        };

        let mut wrapping = Self::new(
            new_layout,
            frame.storage_type,
            *visible_rect,
            *natural_size,
            frame.timestamp,
        );
        // Copy all metadata to the wrapping frame.
        wrapping.metadata.merge_metadata_from(&frame.metadata);
        wrapping.color_space = frame.color_space();
        wrapping.hdr_metadata = frame.hdr_metadata.clone();

        // Don't let a Matryoshka doll of frames occur. `frame` must stay alive
        // since it may have destruction observers (e.g. VideoFramePool), so it
        // goes into `intermediate_wrapped_frame`.
        let mut frame = frame;
        if frame.wrapped_frame.is_some() {
            let inner = frame.wrapped_frame.clone();
            wrapping.intermediate_wrapped_frame = Some(Rc::clone(&frame));
            if let Some(inner) = inner {
                frame = inner;
            }
        }
        wrapping.wrapped_frame = Some(frame);
        Some(Rc::new(wrapping))
    }

    /// `VideoFrame::CreateEOSFrame`: the end-of-stream frame. Its timestamp is
    /// `kNoTimestamp`, not zero.
    pub fn create_eos_frame() -> Option<Rc<VideoFrame>> {
        let layout = layout_create(VideoPixelFormat::Unknown, &Size::default())?;
        let mut frame = Self::new_with_frame_control(
            layout,
            StorageType::Unknown,
            Rect::default(),
            Size::default(),
            NO_TIMESTAMP,
            FrameControlType::Eos,
        );
        frame.metadata.end_of_stream = true;
        Some(Rc::new(frame))
    }

    /// `VideoFrame::CreateColorFrame`: an I420 frame filled with `(y, u, v)`.
    pub fn create_color_frame(
        size: &Size,
        y: u8,
        u: u8,
        v: u8,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        let frame = Self::create_frame(
            VideoPixelFormat::I420,
            size,
            &Rect::from_size(*size),
            size,
            timestamp,
        )?;
        Some(Self::fill_yuv_on_new_frame(frame, y, u, v, None))
    }

    /// `VideoFrame::CreateBlackFrame`.
    pub fn create_black_frame(size: &Size) -> Option<Rc<VideoFrame>> {
        const BLACK_Y: u8 = 0x00;
        const BLACK_UV: u8 = 0x80;
        Self::create_color_frame(size, BLACK_Y, BLACK_UV, BLACK_UV, TimeDelta::default())
    }

    /// `VideoFrame::CreateTransparentFrame`: an I420A frame whose alpha is 0.
    pub fn create_transparent_frame(size: &Size) -> Option<Rc<VideoFrame>> {
        const BLACK_Y: u8 = 0x00;
        const BLACK_UV: u8 = 0x00;
        const TRANSPARENT_A: u8 = 0x00;
        let frame = Self::create_frame(
            VideoPixelFormat::I420A,
            size,
            &Rect::from_size(*size),
            size,
            TimeDelta::default(),
        )?;
        Some(Self::fill_yuva_on_new_frame(
            frame,
            BLACK_Y,
            BLACK_UV,
            BLACK_UV,
            TRANSPARENT_A,
        ))
    }

    /// `FillYUV(frame, y, u, v)`: writes the planes of a frame that was just
    /// created and not yet shared.
    fn fill_yuv_on_new_frame(
        mut frame: Rc<VideoFrame>,
        y: u8,
        u: u8,
        v: u8,
        a: Option<u8>,
    ) -> Rc<VideoFrame> {
        let Some(frame_mut) = Rc::get_mut(&mut frame) else {
            return frame;
        };
        let coded = *frame_mut.coded_size();
        let format = frame_mut.format();
        let values = [y, u, v, a.unwrap_or(0)];
        for (plane, &fill) in values.iter().enumerate().take(num_planes(format)) {
            let rows = Self::rows_of(plane, format, coded.height());
            let row_bytes = Self::row_bytes_for(plane, format, coded.width());
            let stride = frame_mut.stride(plane);
            let bytes = frame_mut.writable_span(plane);
            for row in 0..rows {
                let start = row * stride;
                if let Some(dst) = bytes.get_mut(start..start + row_bytes) {
                    dst.fill(fill);
                }
            }
        }
        frame
    }

    fn fill_yuva_on_new_frame(frame: Rc<VideoFrame>, y: u8, u: u8, v: u8, a: u8) -> Rc<VideoFrame> {
        Self::fill_yuv_on_new_frame(frame, y, u, v, Some(a))
    }

    /// `VideoFrame::AllocateMemory`: allocates the planes of an owned-memory
    /// frame, with each plane's address aligned to the layout's alignment.
    fn allocate_memory(&mut self, zero_initialize_memory: bool) -> bool {
        debug_assert!(self.storage_type == StorageType::OwnedMemory);
        let plane_size = Self::calculate_plane_size_of(&self.layout);
        let buffer_size: usize = plane_size.iter().sum();
        let align = self.layout.buffer_addr_align().max(1);
        let Some(allocation_size) = buffer_size.checked_add(align - 1) else {
            return false;
        };
        // The C++ code calloc()s or malloc()s and returns false when that
        // fails. The buffer is always zeroed, which is allowed for both cases.
        let _ = zero_initialize_memory;
        let mut pixels: Vec<u8> = Vec::new();
        if pixels.try_reserve_exact(allocation_size).is_err() {
            return false;
        }
        pixels.resize(allocation_size, 0);
        self.pixels = pixels;
        // The alignment offset depends on the address of the buffer, which is
        // not a fixed value, so it is computed from the address.
        let address = self.pixels.as_ptr() as usize;
        let alignment_offset = align_up(address, align) - address;
        let mut offset = alignment_offset;
        for (plane, &size) in plane_size
            .iter()
            .enumerate()
            .take(num_planes(self.format()))
        {
            self.plane_ranges[plane] = Some((offset, size));
            offset += size;
        }
        true
    }

    /// Stores `bytes` as the pixels of `plane`, appended to the buffer. The
    /// range is the length of `bytes`.
    fn store_plane(&mut self, plane: usize, bytes: &[u8]) {
        let offset = self.pixels.len();
        self.pixels.extend_from_slice(bytes);
        self.plane_ranges[plane] = Some((offset, bytes.len()));
    }

    // -----------------------------------------------------------------------
    // Static format helpers.
    // -----------------------------------------------------------------------

    /// `VideoFrame::NumPlanes`.
    pub fn num_planes(format: VideoPixelFormat) -> usize {
        num_planes(format)
    }

    /// `VideoFrame::AllocationSize`: the bytes needed for a tightly packed
    /// frame.
    ///
    /// # Panics
    ///
    /// If the sum overflows `usize`.
    pub fn allocation_size(format: VideoPixelFormat, coded_size: &Size) -> usize {
        let mut total: usize = 0;
        for plane in 0..num_planes(format) {
            let area = usize::try_from(Self::plane_size(format, plane, coded_size).area64())
                .expect("plane area fits in usize");
            total = total.checked_add(area).expect("AllocationSize overflows");
        }
        total
    }

    /// `VideoFrame::DetermineAlignedSize`.
    pub fn determine_aligned_size(format: VideoPixelFormat, dimensions: &Size) -> Size {
        let alignment = Self::common_alignment(format);
        let width = align_up(to_usize(dimensions.width()), to_usize(alignment.width()));
        let height = align_up(to_usize(dimensions.height()), to_usize(alignment.height()));
        let adjusted = Size::new(
            i32::try_from(width).expect("width fits in i32"),
            i32::try_from(height).expect("height fits in i32"),
        );
        debug_assert!(
            adjusted.width() % alignment.width() == 0
                && adjusted.height() % alignment.height() == 0
        );
        adjusted
    }

    /// `VideoFrame::PlaneSize`: the plane size in bytes.
    pub fn plane_size(format: VideoPixelFormat, plane: usize, coded_size: &Size) -> Size {
        let mut size = Self::plane_size_in_samples(format, plane, coded_size);
        let bytes = Self::bytes_per_element(format, plane);
        let width = size.width() * bytes;
        size.set_width(width);
        size
    }

    /// `VideoFrame::PlaneSizeInSamples`.
    pub fn plane_size_in_samples(
        format: VideoPixelFormat,
        plane: usize,
        coded_size: &Size,
    ) -> Size {
        debug_assert!(Self::is_valid_plane(format, plane));
        let subsample = Self::sample_size(format, plane);
        let w = align_up(to_usize(coded_size.width()), to_usize(subsample.width()))
            / to_usize(subsample.width());
        let h = align_up(to_usize(coded_size.height()), to_usize(subsample.height()))
            / to_usize(subsample.height());
        Size::new(
            i32::try_from(w).expect("width fits in i32"),
            i32::try_from(h).expect("height fits in i32"),
        )
    }

    /// `VideoFrame::PlaneHorizontalBitsPerPixel`.
    pub fn plane_horizontal_bits_per_pixel(format: VideoPixelFormat, plane: usize) -> i32 {
        debug_assert!(Self::is_valid_plane(format, plane));
        let bits_per_element = 8 * Self::bytes_per_element(format, plane);
        let horiz_pixels_per_element = Self::sample_size(format, plane).width();
        debug_assert!(bits_per_element % horiz_pixels_per_element == 0);
        bits_per_element / horiz_pixels_per_element
    }

    /// `VideoFrame::PlaneBitsPerPixel`.
    pub fn plane_bits_per_pixel(format: VideoPixelFormat, plane: usize) -> i32 {
        debug_assert!(Self::is_valid_plane(format, plane));
        Self::plane_horizontal_bits_per_pixel(format, plane)
            / Self::sample_size(format, plane).height()
    }

    /// `VideoFrame::RowBytes`: bytes per row of a plane, for `width` pixels.
    pub fn row_bytes_for(plane: usize, format: VideoPixelFormat, width: i32) -> usize {
        debug_assert!(Self::is_valid_plane(format, plane));
        Self::bytes_per_element(format, plane) as usize * Self::columns_of(plane, format, width)
    }

    /// `VideoFrame::BytesPerElement`.
    ///
    /// # Panics
    ///
    /// For `Unknown` and for plane indices that the format does not have
    /// (`NOTREACHED` in the C++ code).
    pub fn bytes_per_element(format: VideoPixelFormat, plane: usize) -> i32 {
        use VideoPixelFormat as F;
        debug_assert!(Self::is_valid_plane(format, plane));
        match format {
            F::Rgbaf16 => 8,
            F::Argb
            | F::Bgra
            | F::Xrgb
            | F::Abgr
            | F::Xbgr
            | F::Xr30
            | F::Xb30
            | F::Y410
            | F::Y210 => 4,
            F::Rgb24 => 3,
            F::Y16
            | F::Uyvy
            | F::Yuy2
            | F::Yuv420P10
            | F::Yuv422P10
            | F::Yuv444P10
            | F::Yuv420P12
            | F::Yuv422P12
            | F::Yuv444P12
            | F::Yuv420AP10
            | F::Yuv422AP10
            | F::Yuv444AP10 => 2,
            F::Nv12 | F::Nv16 | F::Nv21 | F::Nv24 => match plane {
                0 => 1,
                1 => 2,
                _ => unreachable!("NV12-style formats have two planes"),
            },
            F::Nv12A => match plane {
                0 => 1,
                1 => 2,
                2 => 1,
                _ => unreachable!("NV12A has three planes"),
            },
            F::P010Le | F::P210Le | F::P410Le => match plane {
                0 => 2,
                1 => 4,
                _ => unreachable!("P010-style formats have two planes"),
            },
            F::Yv12 | F::I420 | F::I422 | F::I420A | F::I444 | F::I422A | F::I444A => 1,
            F::Mjpeg => 0,
            F::Unknown => unreachable!("BytesPerElement(PIXEL_FORMAT_UNKNOWN)"),
        }
    }

    /// `VideoFrame::ComputeStrides`.
    pub fn compute_strides(format: VideoPixelFormat, coded_size: &Size) -> Vec<usize> {
        let count = num_planes(format);
        if count == 1 {
            vec![Self::row_bytes_for(0, format, coded_size.width())]
        } else {
            (0..count)
                .map(|plane| {
                    align_up(
                        Self::row_bytes_for(plane, format, coded_size.width()),
                        FRAME_ADDRESS_ALIGNMENT,
                    )
                })
                .collect()
        }
    }

    /// `VideoFrame::Rows`: rows of a plane for `height` lines.
    pub fn rows_of(plane: usize, format: VideoPixelFormat, height: i32) -> usize {
        debug_assert!(Self::is_valid_plane(format, plane));
        let sample_height = Self::sample_size(format, plane).height();
        align_up(to_usize(height), to_usize(sample_height)) / to_usize(sample_height)
    }

    /// `VideoFrame::Columns`: columns of a plane for `width` pixels.
    pub fn columns_of(plane: usize, format: VideoPixelFormat, width: i32) -> usize {
        debug_assert!(Self::is_valid_plane(format, plane));
        let sample_width = Self::sample_size(format, plane).width();
        align_up(to_usize(width), to_usize(sample_width)) / to_usize(sample_width)
    }

    /// `VideoFrame::IsValidPlane`.
    pub fn is_valid_plane(format: VideoPixelFormat, plane: usize) -> bool {
        debug_assert!(num_planes(format) <= MAX_PLANES);
        plane < num_planes(format)
    }

    /// `VideoFrame::SampleSize`: the size of a subsample of `plane`, for
    /// example 2x2 for the U plane of I420.
    ///
    /// # Panics
    ///
    /// For a plane that the format does not have (`NOTREACHED`).
    pub fn sample_size(format: VideoPixelFormat, plane: usize) -> Size {
        use VideoPixelFormat as F;
        debug_assert!(Self::is_valid_plane(format, plane));
        match plane {
            Plane::Y | Plane::A => Size::new(1, 1),
            Plane::U | Plane::V => match format {
                F::I444
                | F::Yuv444P10
                | F::Yuv444P12
                | F::Y16
                | F::I444A
                | F::Yuv444AP10
                | F::Nv24
                | F::P410Le => Size::new(1, 1),
                F::I422
                | F::Yuv422P10
                | F::Yuv422P12
                | F::I422A
                | F::Yuv422AP10
                | F::Nv16
                | F::P210Le => Size::new(2, 1),
                F::Yv12
                | F::I420
                | F::I420A
                | F::Nv12
                | F::Nv21
                | F::Yuv420P10
                | F::Yuv420P12
                | F::P010Le
                | F::Yuv420AP10 => Size::new(2, 2),
                F::Nv12A => {
                    if plane == Plane::UV {
                        Size::new(2, 2)
                    } else {
                        Size::new(1, 1)
                    }
                }
                F::Uyvy
                | F::Unknown
                | F::Yuy2
                | F::Argb
                | F::Xrgb
                | F::Rgb24
                | F::Mjpeg
                | F::Abgr
                | F::Xbgr
                | F::Xr30
                | F::Xb30
                | F::Bgra
                | F::Rgbaf16
                | F::Y410
                | F::Y210 => unreachable!("SampleSize of a format without chroma planes"),
            },
            _ => unreachable!("SampleSize of a plane index beyond kA"),
        }
    }

    /// `VideoFrame::CommonAlignment`: the largest sample size over the planes.
    fn common_alignment(format: VideoPixelFormat) -> Size {
        let mut max_sample_width = 0;
        let mut max_sample_height = 0;
        for plane in 0..num_planes(format) {
            let sample = Self::sample_size(format, plane);
            max_sample_width = max_sample_width.max(sample.width());
            max_sample_height = max_sample_height.max(sample.height());
        }
        Size::new(max_sample_width, max_sample_height)
    }

    /// `VideoFrame::StorageTypeToString`.
    pub fn storage_type_to_string(storage_type: StorageType) -> String {
        match storage_type {
            StorageType::Unknown => "UNKNOWN",
            StorageType::Opaque => "OPAQUE",
            StorageType::UnownedMemory => "UNOWNED_MEMORY",
            StorageType::OwnedMemory => "OWNED_MEMORY",
            StorageType::Shmem => "SHMEM",
            StorageType::Dmabufs => "DMABUFS",
            StorageType::MappableSharedImage => "MAPPABLE_SHARED_IMAGE",
        }
        .to_string()
    }

    /// `VideoFrame::StorageTypeAllowsDirectCpuAccess`. CPU memory is the only
    /// storage that is mappable at the level of the frame itself.
    pub fn storage_type_allows_direct_cpu_access(storage_type: StorageType) -> bool {
        matches!(
            storage_type,
            StorageType::UnownedMemory | StorageType::OwnedMemory | StorageType::Shmem
        )
    }

    /// `VideoFrame::ConfigToString`.
    pub fn config_to_string(
        format: VideoPixelFormat,
        storage_type: StorageType,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
    ) -> String {
        format!(
            "format:{} storage_type:{} coded_size:{} visible_rect:{} natural_size:{}",
            video_types::video_pixel_format_to_string(format),
            Self::storage_type_to_string(storage_type),
            size_to_string(coded_size),
            rect_to_string(visible_rect),
            size_to_string(natural_size),
        )
    }

    /// `VideoFrame::BitDepth`.
    pub fn bit_depth(&self) -> usize {
        video_types::bit_depth(self.format())
    }

    // -----------------------------------------------------------------------
    // Layout and geometry accessors.
    // -----------------------------------------------------------------------

    /// `VideoFrame::layout`.
    pub fn layout(&self) -> &VideoFrameLayout {
        &self.layout
    }

    /// `VideoFrame::format`.
    pub fn format(&self) -> VideoPixelFormat {
        self.layout.format()
    }

    /// `VideoFrame::storage_type`.
    pub fn storage_type(&self) -> StorageType {
        self.storage_type
    }

    /// `VideoFrame::coded_size`: the full dimensions of the frame data.
    pub fn coded_size(&self) -> &Size {
        self.layout.coded_size()
    }

    /// `VideoFrame::visible_rect`: the part of the coded area that is shown.
    pub fn visible_rect(&self) -> &Rect {
        &self.visible_rect
    }

    /// `VideoFrame::natural_size`: the size the visible rectangle is scaled to
    /// when presented.
    pub fn natural_size(&self) -> &Size {
        &self.natural_size
    }

    /// `VideoFrame::stride`.
    ///
    /// # Panics
    ///
    /// If `plane` is not a plane of the format.
    pub fn stride(&self, plane: usize) -> usize {
        assert!(Self::is_valid_plane(self.format(), plane), "invalid plane");
        assert!(plane < self.layout.num_planes(), "plane out of range");
        self.layout.planes()[plane].stride
    }

    /// `VideoFrame::row_bytes`.
    pub fn row_bytes(&self, plane: usize) -> i32 {
        Self::row_bytes_for(plane, self.format(), self.coded_size().width()) as i32
    }

    /// `VideoFrame::rows`.
    pub fn rows(&self, plane: usize) -> i32 {
        Self::rows_of(plane, self.format(), self.coded_size().height()) as i32
    }

    /// `VideoFrame::columns`.
    pub fn columns(&self, plane: usize) -> i32 {
        Self::columns_of(plane, self.format(), self.coded_size().width()) as i32
    }

    /// `VideoFrame::GetVisibleRowBytes`.
    pub fn get_visible_row_bytes(&self, plane: usize) -> i32 {
        Self::row_bytes_for(plane, self.format(), self.visible_rect.width()) as i32
    }

    /// `VideoFrame::GetVisibleRows`.
    pub fn get_visible_rows(&self, plane: usize) -> i32 {
        Self::rows_of(plane, self.format(), self.visible_rect.height()) as i32
    }

    /// `VideoFrame::GetVisibleColumns`.
    pub fn get_visible_columns(&self, plane: usize) -> i32 {
        Self::columns_of(plane, self.format(), self.visible_rect.width()) as i32
    }

    /// `VideoFrame::HasDirectCpuAccess`.
    pub fn has_direct_cpu_access(&self) -> bool {
        Self::storage_type_allows_direct_cpu_access(self.storage_type)
    }

    // -----------------------------------------------------------------------
    // Pixel access.
    // -----------------------------------------------------------------------

    /// The bytes of `plane`, from this frame or from the frame it wraps.
    fn plane_bytes(&self, plane: usize) -> &[u8] {
        if let Some(wrapped) = &self.wrapped_frame {
            return wrapped.plane_bytes(plane);
        }
        match self.plane_ranges.get(plane).copied().flatten() {
            Some((offset, len)) => &self.pixels[offset..offset + len],
            None => &[],
        }
    }

    /// `VideoFrame::data_span`.
    ///
    /// # Panics
    ///
    /// If `plane` is not a plane of the format, or the frame has no direct
    /// CPU access.
    pub fn data_span(&self, plane: usize) -> &[u8] {
        assert!(Self::is_valid_plane(self.format(), plane), "invalid plane");
        assert!(self.has_direct_cpu_access(), "no direct CPU access");
        self.plane_bytes(plane)
    }

    /// `VideoFrame::data`: `None` where the C++ code returns `nullptr`.
    pub fn data(&self, plane: usize) -> Option<&[u8]> {
        let span = self.data_span(plane);
        if span.is_empty() {
            None
        } else {
            Some(span)
        }
    }

    /// `VideoFrame::writable_span`.
    ///
    /// # Panics
    ///
    /// If the storage is `Shmem`, if the frame has no direct CPU access, or if
    /// the frame wraps another frame (writes through a wrapper are not
    /// supported by this port).
    pub fn writable_span(&mut self, plane: usize) -> &mut [u8] {
        assert!(
            self.storage_type != StorageType::Shmem,
            "CHECK_NE(storage_type, SHMEM)"
        );
        assert!(Self::is_valid_plane(self.format(), plane), "invalid plane");
        assert!(self.has_direct_cpu_access(), "no direct CPU access");
        assert!(
            self.wrapped_frame.is_none(),
            "writes through a wrapping frame are not supported"
        );
        match self.plane_ranges.get(plane).copied().flatten() {
            Some((offset, len)) => &mut self.pixels[offset..offset + len],
            None => &mut [],
        }
    }

    /// `VideoFrame::writable_data`: `None` where the C++ code returns
    /// `nullptr`.
    pub fn writable_data(&mut self, plane: usize) -> Option<&mut [u8]> {
        let span = self.writable_span(plane);
        if span.is_empty() {
            None
        } else {
            Some(span)
        }
    }

    /// `VideoFrame::GetVisibleDataInternal`: the part of `data` that holds the
    /// visible area of `plane`. Returns the offset and the length.
    fn visible_plane_range(&self, data_len: usize, plane: usize) -> (usize, usize) {
        debug_assert!(Self::is_valid_plane(self.format(), plane));
        debug_assert!(self.has_direct_cpu_access());
        if data_len == 0 {
            return (0, 0);
        }

        // Calculate an offset that is aligned for all planes.
        let alignment = Self::common_alignment(self.format());
        let offset_x = align_down(to_usize(self.visible_rect.x()), to_usize(alignment.width()));
        let offset_y = align_down(
            to_usize(self.visible_rect.y()),
            to_usize(alignment.height()),
        );

        let plane_stride = self.stride(plane);
        let subsample = Self::sample_size(self.format(), plane);
        debug_assert!(offset_x.is_multiple_of(to_usize(subsample.width())));
        debug_assert!(offset_y.is_multiple_of(to_usize(subsample.height())));

        // Row offset plus column offset.
        let row_offset = plane_stride
            .checked_mul(offset_y / to_usize(subsample.height()))
            .expect("visible offset overflows");
        let column_offset = (Self::bytes_per_element(self.format(), plane) as usize)
            .checked_mul(offset_x / to_usize(subsample.width()))
            .expect("visible offset overflows");
        let visible_plane_offset = row_offset
            .checked_add(column_offset)
            .expect("visible offset overflows");

        let visible_rows = to_usize(self.get_visible_rows(plane));
        let visible_row_bytes = to_usize(self.get_visible_row_bytes(plane));

        // In the last row, bytes between the visible width and the stride are
        // not part of the visible plane.
        let visible_plane_size = if visible_rows > 0 {
            plane_stride
                .checked_mul(visible_rows - 1)
                .and_then(|v| v.checked_add(visible_row_bytes))
                .expect("visible size overflows")
        } else {
            0
        };
        (visible_plane_offset, visible_plane_size)
    }

    /// `VideoFrame::GetVisiblePlaneData`.
    pub fn get_visible_plane_data(&self, plane: usize) -> &[u8] {
        let data = self.plane_bytes(plane);
        let (offset, size) = self.visible_plane_range(data.len(), plane);
        if data.is_empty() {
            return &[];
        }
        &data[offset..offset + size]
    }

    /// `VideoFrame::GetWritableVisiblePlaneData`.
    ///
    /// # Panics
    ///
    /// Under the same conditions as [`VideoFrame::writable_span`].
    pub fn get_writable_visible_plane_data(&mut self, plane: usize) -> &mut [u8] {
        assert!(
            self.storage_type != StorageType::Shmem,
            "CHECK_NE(storage_type, SHMEM)"
        );
        assert!(
            self.wrapped_frame.is_none(),
            "writes through a wrapping frame are not supported"
        );
        let len = self.plane_bytes(plane).len();
        let (offset, size) = self.visible_plane_range(len, plane);
        match self.plane_ranges.get(plane).copied().flatten() {
            Some((start, _)) if len > 0 => {
                let begin = start + offset;
                &mut self.pixels[begin..begin + size]
            }
            _ => &mut [],
        }
    }

    /// `VideoFrame::visible_data`: `None` where the C++ code returns `nullptr`.
    pub fn visible_data(&self, plane: usize) -> Option<&[u8]> {
        let span = self.get_visible_plane_data(plane);
        if span.is_empty() {
            None
        } else {
            Some(span)
        }
    }

    /// `VideoFrame::GetWritableVisibleData`: `None` where the C++ code returns
    /// `nullptr`.
    pub fn get_writable_visible_data(&mut self, plane: usize) -> Option<&mut [u8]> {
        let span = self.get_writable_visible_plane_data(plane);
        if span.is_empty() {
            None
        } else {
            Some(span)
        }
    }

    // -----------------------------------------------------------------------
    // Color and metadata.
    // -----------------------------------------------------------------------

    /// `VideoFrame::ColorSpace`.
    pub fn color_space(&self) -> ColorSpace {
        self.color_space
    }

    /// `VideoFrame::set_color_space`.
    ///
    /// # Panics
    ///
    /// If the frame has a shared image whose color space is different.
    pub fn set_color_space(&mut self, color_space: ColorSpace) {
        // The color spaces must match for frames created from a shared image.
        if self.has_shared_image() {
            assert!(
                color_space == *self.shared_image().color_space(),
                "CHECK_EQ(color_space, shared_image()->color_space())"
            );
        }
        self.color_space = color_space;
    }

    /// `VideoFrame::CompatRGBColorSpace`: the full-range RGB color space, with
    /// the compatible sRGB transfer function. Falls back to sRGB.
    pub fn compat_rgb_color_space(&self) -> ColorSpace {
        let rgb_color_space = self.color_space().get_as_full_range_rgb();
        if !rgb_color_space.is_valid() {
            return ColorSpace::create_srgb();
        }
        rgb_color_space
            .get_with_compat_srgb(ui_gfx_s3::color_space::CompatSRGB::PrimariesAndTransfer)
    }

    /// `VideoFrame::hdr_metadata`.
    pub fn hdr_metadata(&self) -> &HdrMetadata {
        &self.hdr_metadata
    }

    /// `VideoFrame::set_hdr_metadata`.
    pub fn set_hdr_metadata(&mut self, hdr_metadata: HdrMetadata) {
        self.hdr_metadata = hdr_metadata;
    }

    /// `VideoFrame::metadata`.
    pub fn metadata(&self) -> &VideoFrameMetadata {
        &self.metadata
    }

    /// `VideoFrame::metadata` (mutable).
    pub fn metadata_mut(&mut self) -> &mut VideoFrameMetadata {
        &mut self.metadata
    }

    /// `VideoFrame::set_metadata`.
    pub fn set_metadata(&mut self, metadata: VideoFrameMetadata) {
        self.metadata = metadata;
    }

    /// `VideoFrame::clear_metadata`.
    pub fn clear_metadata(&mut self) {
        self.set_metadata(VideoFrameMetadata::default());
    }

    /// `VideoFrame::timestamp`.
    pub fn timestamp(&self) -> TimeDelta {
        self.timestamp
    }

    /// `VideoFrame::set_timestamp`.
    pub fn set_timestamp(&mut self, timestamp: TimeDelta) {
        self.timestamp = timestamp;
    }

    /// `VideoFrame::unique_id`.
    pub fn unique_id(&self) -> VideoFrameId {
        self.unique_id
    }

    /// `VideoFrame::IsSameAllocation`.
    pub fn is_same_allocation(
        &self,
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
    ) -> bool {
        // CreateFrameInternal() changes coded_size to new_coded_size. Match
        // that behavior here.
        let new_coded_size = Self::determine_aligned_size(format, coded_size);
        self.format() == format
            && *self.coded_size() == new_coded_size
            && self.visible_rect == *visible_rect
            && self.natural_size == *natural_size
    }

    // -----------------------------------------------------------------------
    // Shared images and sync tokens.
    // -----------------------------------------------------------------------

    /// `VideoFrame::HasSharedImage`.
    pub fn has_shared_image(&self) -> bool {
        match &self.wrapped_frame {
            Some(wrapped) => wrapped.has_shared_image(),
            None => self.shared_image.is_some(),
        }
    }

    /// `VideoFrame::HasMappableSharedImage`.
    pub fn has_mappable_shared_image(&self) -> bool {
        self.storage_type == StorageType::MappableSharedImage
    }

    /// `VideoFrame::acquire_sync_token`.
    ///
    /// # Panics
    ///
    /// If the frame has no shared image.
    pub fn acquire_sync_token(&self) -> SyncToken {
        assert!(self.has_shared_image(), "CHECK(HasSharedImage())");
        match &self.wrapped_frame {
            Some(wrapped) => wrapped.acquire_sync_token(),
            None => *lock(&self.acquire_sync_token),
        }
    }

    /// `VideoFrame::shared_image`.
    ///
    /// # Panics
    ///
    /// If the frame has no shared image.
    pub fn shared_image(&self) -> Rc<ClientSharedImage> {
        assert!(self.has_shared_image(), "CHECK(HasSharedImage())");
        match &self.wrapped_frame {
            Some(wrapped) => wrapped.shared_image(),
            None => self
                .shared_image
                .clone()
                .expect("a frame with a shared image holds one"),
        }
    }

    /// `VideoFrame::UpdateReleaseSyncToken`: inserts a new sync token after
    /// waiting on the previous one, and returns the new token.
    pub fn update_release_sync_token(&self, client: &mut dyn SyncTokenClient) -> SyncToken {
        debug_assert!(self.has_shared_image());
        if let Some(wrapped) = &self.wrapped_frame {
            return wrapped.update_release_sync_token(client);
        }
        let mut token = lock(&self.release_sync_token);
        // Wait on the previous sync point before inserting a new one, so that
        // the release callback knows the previous point occurred.
        if token.has_data() {
            client.wait_sync_token(&token);
        }
        client.generate_sync_token(&mut token);
        *token
    }

    /// `VideoFrame::UpdateAcquireSyncToken`.
    pub fn update_acquire_sync_token(&self, token: SyncToken) {
        debug_assert!(self.has_shared_image());
        if let Some(wrapped) = &self.wrapped_frame {
            return wrapped.update_acquire_sync_token(token);
        }
        *lock(&self.acquire_sync_token) = token;
    }

    // -----------------------------------------------------------------------
    // Release callbacks and destruction observers.
    // -----------------------------------------------------------------------

    /// `VideoFrame::SetReleaseMailboxCB`: the callback runs with the release
    /// sync token and ignores the lost-resource flag.
    ///
    /// # Panics
    ///
    /// If a release callback is already set, or the frame wraps another frame.
    pub fn set_release_mailbox_cb(&mut self, release_mailbox_cb: ReleaseMailboxCb) {
        self.set_release_mailbox_cb_with_lost_resource(Box::new(move |token, _lost_resource| {
            release_mailbox_cb(token)
        }));
    }

    /// `VideoFrame::SetReleaseMailboxCB` with `ReleaseMailboxCBWithLostResource`.
    ///
    /// # Panics
    ///
    /// If a release callback is already set, or the frame wraps another frame.
    pub fn set_release_mailbox_cb_with_lost_resource(
        &mut self,
        release_mailbox_cb: ReleaseMailboxCbWithLostResource,
    ) {
        debug_assert!(self.shared_image_release_cb.is_none());
        // Not relayed to `wrapped_frame`: this method is not thread safe, and
        // only the owner of the wrapped frame may call it.
        assert!(self.wrapped_frame.is_none(), "DCHECK(!wrapped_frame_)");
        self.shared_image_release_cb = Some(release_mailbox_cb);
    }

    /// `VideoFrame::HasReleaseMailboxCB`.
    pub fn has_release_mailbox_cb(&self) -> bool {
        match &self.wrapped_frame {
            Some(wrapped) => wrapped.has_release_mailbox_cb(),
            None => self.shared_image_release_cb.is_some(),
        }
    }

    /// `VideoFrame::SetLostSharedImageResource`.
    pub fn set_lost_shared_image_resource(&self) {
        if let Some(wrapped) = &self.wrapped_frame {
            wrapped.set_lost_shared_image_resource();
            return;
        }
        self.lost_shared_image_resource
            .store(true, Ordering::Relaxed);
    }

    /// `VideoFrame::AddDestructionObserver`: `callback` runs when the frame is
    /// destroyed, from the thread that drops the last reference.
    pub fn add_destruction_observer(&self, callback: Box<dyn FnOnce() + Send>) {
        lock(&self.done_callbacks).push(callback);
    }

    /// `VideoFrame::HasDmaBufs`.
    pub fn has_dma_bufs(&self) -> bool {
        self.num_dmabuf_fds() > 0
    }

    /// `VideoFrame::NumDmabufFds`.
    pub fn num_dmabuf_fds(&self) -> usize {
        match &self.wrapped_frame {
            Some(wrapped) => wrapped.num_dmabuf_fds(),
            None => self.dmabuf_fds.len(),
        }
    }

    /// `VideoFrame::GetDmabufFd`. The descriptor is still owned by the frame.
    ///
    /// # Panics
    ///
    /// If `i` is out of range, or the storage is not `Dmabufs`.
    pub fn get_dmabuf_fd(&self, i: usize) -> RawFd {
        match &self.wrapped_frame {
            Some(wrapped) => wrapped.get_dmabuf_fd(i),
            None => {
                debug_assert_eq!(self.storage_type, StorageType::Dmabufs);
                self.dmabuf_fds[i].as_raw_fd()
            }
        }
    }

    // -----------------------------------------------------------------------
    // Hashing for tests.
    // -----------------------------------------------------------------------

    /// `VideoFrame::UpdateHashWithFrameForTesting`: feeds the pixels of `frame`
    /// to `hasher`, row by row. With `visible_data_only`, only the visible area
    /// is fed; otherwise the whole coded area.
    ///
    /// # Panics
    ///
    /// If a row is outside the plane data (`CHECK` in the C++ subspan).
    pub fn update_hash_with_frame_for_testing<H: FrameHasher>(
        hasher: &mut H,
        frame: &VideoFrame,
        visible_data_only: bool,
    ) {
        for plane in 0..num_planes(frame.format()) {
            let rows = if visible_data_only {
                frame.get_visible_rows(plane)
            } else {
                frame.rows(plane)
            };
            let row_bytes = if visible_data_only {
                frame.get_visible_row_bytes(plane)
            } else {
                frame.row_bytes(plane)
            };
            let rows = to_usize(rows);
            let row_bytes = to_usize(row_bytes);
            let plane_data = frame.plane_bytes(plane);
            let stride = frame.stride(plane);
            for row in 0..rows {
                let start = stride * row;
                assert!(
                    start + row_bytes <= plane_data.len(),
                    "row out of plane data"
                );
                hasher.update(&plane_data[start..start + row_bytes]);
            }
        }
    }

    /// `VideoFrame::HexHashOfFrameForTesting`: the SHA-256 of the pixels of
    /// `frame`, as lowercase hex. `H` is the SHA-256 implementation the caller
    /// supplies.
    pub fn hex_hash_of_frame_for_testing<H: Sha256Hasher>(
        frame: &VideoFrame,
        visible_data_only: bool,
    ) -> String {
        let mut hasher = H::new();
        Self::update_hash_with_frame_for_testing(&mut hasher, frame, visible_data_only);
        let hash = hasher.finish();
        let mut hex = String::with_capacity(hash.len() * 2);
        for byte in hash {
            // Writing to a String cannot fail.
            let _ = write!(hex, "{byte:02x}");
        }
        hex
    }

    // -----------------------------------------------------------------------
    // Text output and bit depth.
    // -----------------------------------------------------------------------

    /// `VideoFrame::AsHumanReadableString`.
    pub fn as_human_readable_string(&self) -> String {
        if self.metadata().end_of_stream {
            return "end of stream".to_string();
        }
        let mut s = Self::config_to_string(
            self.format(),
            self.storage_type,
            self.coded_size(),
            &self.visible_rect,
            &self.natural_size,
        );
        // The C++ code also prints the color space, the HDR metadata and the
        // shared image. Those need ToString functions that are not in this
        // crate's dependencies yet, so only the configuration is printed.
        let _ = write!(s, " timestamp:{}", self.timestamp.in_micros());
        s
    }

    // -----------------------------------------------------------------------
    // Helpers that exist in the C++ class as private statics.
    // -----------------------------------------------------------------------

    /// `VideoFrame::CalculatePlaneSize(layout)`: the size of each plane.
    fn calculate_plane_size_of(layout: &VideoFrameLayout) -> Vec<usize> {
        layout.planes().iter().map(|plane| plane.size).collect()
    }

    /// `VideoFrame::CalculatePlaneSize()`.
    pub fn calculate_plane_size(&self) -> Vec<usize> {
        Self::calculate_plane_size_of(&self.layout)
    }
}

/// `gfx::Size::ToString()`: "WxH".
fn size_to_string(size: &Size) -> String {
    format!("{}x{}", size.width(), size.height())
}

/// `gfx::Rect::ToString()`: the origin as `Point::ToString` ("x,y"), a space,
/// and the size as `Size::ToString` ("WxH").
fn rect_to_string(rect: &Rect) -> String {
    format!(
        "{},{} {}x{}",
        rect.x(),
        rect.y(),
        rect.width(),
        rect.height()
    )
}

/// Locks a mutex, recovering the data after a poisoned lock. The guarded data
/// is always valid, since the critical sections do not panic.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl Drop for VideoFrame {
    fn drop(&mut self) {
        if let Some(release) = self.shared_image_release_cb.take() {
            let release_sync_token = *lock(&self.release_sync_token);
            let lost = self.lost_shared_image_resource.load(Ordering::Relaxed);
            release(&release_sync_token, lost);
        }

        // Run the destruction observers, after taking them out of the lock.
        let done_callbacks = std::mem::take(&mut *lock(&self.done_callbacks));
        for callback in done_callbacks {
            callback();
        }

        // Walk the chain of `intermediate_wrapped_frame` without recursion,
        // dropping every frame that is only referenced from this chain.
        let mut next = self.intermediate_wrapped_frame.take();
        while let Some(mut frame) = next {
            match Rc::get_mut(&mut frame) {
                Some(inner) => next = inner.intermediate_wrapped_frame.take(),
                None => break,
            }
        }
    }
}
