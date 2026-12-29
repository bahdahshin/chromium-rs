// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/codec/utils.h` and `remoting/codec/utils.cc`.
//!
//! The C++ runs the colour conversion of large regions on the thread pool. Here
//! the strips run one after another on the calling thread. The strips do not
//! overlap, so the output is the same. The worker count is still computed as in
//! C++, and it still chooses between one pass and strips.

use std::cell::Cell;

use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopRect;
use remoting_base_s3::util::{
    desktop_rect_make_ltrb, desktop_size_is_empty, get_row_aligned_rect, round_to_twos_multiple,
};

use crate::desktop_frame::{DesktopFrame, FourCc, BYTES_PER_PIXEL, FOURCC_ABGR, FOURCC_ARGB};
use crate::desktop_region::{
    rect_contains_rect, rect_height, rect_is_empty, rect_make_size, rect_top_left, rect_union_with,
    rect_width, DesktopRegion,
};
use crate::libyuv::{I420Mut, Libyuv, Nv12Mut, PlaneMut, PlaneRef, YuvRef};

/// Minimum pixel count (about 25% of a 1080p frame) for the conversions to use
/// more than one worker. `kParallelYuvConversionPixelThreshold`.
pub const PARALLEL_YUV_CONVERSION_PIXEL_THRESHOLD: i64 = 512_000;

/// `kPixelsPerWorker` of `GetMaxParallelWorkers()`.
const PIXELS_PER_WORKER: i64 = 128_000;

/// The most workers that one conversion uses.
const MAX_WORKERS: i64 = 8;

const _: () = assert!(PARALLEL_YUV_CONVERSION_PIXEL_THRESHOLD >= PIXELS_PER_WORKER);

thread_local! {
    /// `g_parallel_cpu_cap_override_for_testing`. It is per thread, so that the
    /// tests do not change each other's worker count.
    static PARALLEL_CPU_CAP_OVERRIDE: Cell<i32> = const { Cell::new(0) };
}

/// Overrides the `(NumberOfProcessors() + 1) / 2` worker cap in
/// [`get_max_parallel_workers`] for the current thread, until it is dropped.
/// It is `ScopedParallelConversionCpuCapForTesting`.
#[derive(Debug)]
pub struct ScopedParallelConversionCpuCapForTesting {
    previous_override: i32,
}

impl ScopedParallelConversionCpuCapForTesting {
    /// Sets the cap to `max_workers`.
    ///
    /// # Panics
    ///
    /// Panics if `max_workers` is not positive (`CHECK_GT`).
    pub fn new(max_workers: i32) -> Self {
        assert!(max_workers > 0, "max_workers must be positive");
        let previous_override = PARALLEL_CPU_CAP_OVERRIDE.with(|cap| cap.replace(max_workers));
        Self { previous_override }
    }
}

impl Drop for ScopedParallelConversionCpuCapForTesting {
    fn drop(&mut self) {
        let previous = self.previous_override;
        PARALLEL_CPU_CAP_OVERRIDE.with(|cap| cap.set(previous));
    }
}

/// `to_usize` for sizes and offsets that the caller has checked are not
/// negative.
fn to_usize(value: i32) -> usize {
    debug_assert!(value >= 0);
    usize::try_from(value).unwrap_or(0)
}

/// `base::SysInfo::NumberOfProcessors()`.
pub(crate) fn number_of_processors() -> i32 {
    std::thread::available_parallelism()
        .map(|n| i32::try_from(n.get()).unwrap_or(i32::MAX))
        .unwrap_or(1)
}

/// The bytes from `offset` to the end of `plane`, as a plane with the same
/// stride.
///
/// # Panics
///
/// Panics if `offset` is past the end of the plane, as `subspan()` checks.
fn plane_from<'a>(plane: &'a mut PlaneMut<'_>, offset: usize) -> PlaneMut<'a> {
    PlaneMut {
        data: &mut plane.data[offset..],
        stride: plane.stride,
    }
}

/// The bytes from `offset` to the end of `plane`, as a read-only plane.
///
/// # Panics
///
/// Panics if `offset` is past the end of the plane.
fn plane_ref_from(plane: PlaneRef<'_>, offset: usize) -> PlaneRef<'_> {
    PlaneRef {
        data: &plane.data[offset..],
        stride: plane.stride,
    }
}

/// `GetRegionPixelCount()`: the number of pixels in `region`.
fn get_region_pixel_count(region: &DesktopRegion) -> i64 {
    region
        .iter()
        .map(|rect| i64::from(rect_width(&rect)) * i64::from(rect_height(&rect)))
        .sum()
}

/// `GetMaxParallelWorkers()`: how many workers a conversion of `yuv_pixels`
/// pixels may use. One when the conversion is too small.
fn get_max_parallel_workers(yuv_pixels: i64) -> usize {
    if yuv_pixels < PARALLEL_YUV_CONVERSION_PIXEL_THRESHOLD {
        return 1;
    }
    let override_cap = PARALLEL_CPU_CAP_OVERRIDE.with(Cell::get);
    let cpu_cap: i64 = if override_cap > 0 {
        i64::from(override_cap)
    } else {
        std::cmp::max(1, (i64::from(number_of_processors()) + 1) / 2)
    };
    let workers = cpu_cap.min(yuv_pixels / PIXELS_PER_WORKER).min(MAX_WORKERS);
    usize::try_from(workers).unwrap_or(1)
}

/// `AppendRectStrips()`: appends up to `num_strips` horizontal strips of `rect`,
/// whose Y offsets are even, so that workers write to disjoint 2x2 chroma rows.
fn append_rect_strips(rect: &DesktopRect, num_strips: i32, strips: &mut Vec<DesktopRect>) {
    let clamped_strips = num_strips.clamp(1, std::cmp::max(1, rect_height(rect) / 4));
    let mut y0 = rect.top;
    for s in 1..=clamped_strips {
        let y1 = if s == clamped_strips {
            rect.bottom
        } else {
            let scaled = (i64::from(rect_height(rect)) * i64::from(s)) / i64::from(clamped_strips);
            rect.top + round_to_twos_multiple(scaled as i32)
        };
        if y1 > y0 {
            strips.push(desktop_rect_make_ltrb(rect.left, y0, rect.right, y1));
            y0 = y1;
        }
    }
}

/// `SplitRectIntoStrips()`.
fn split_rect_into_strips(rect: &DesktopRect, target_strips: usize) -> Vec<DesktopRect> {
    let mut strips = Vec::with_capacity(target_strips);
    append_rect_strips(
        rect,
        i32::try_from(target_strips).unwrap_or(i32::MAX),
        &mut strips,
    );
    strips
}

/// `SplitRegionIntoStrips()`: splits each rect of `region` into strips in
/// proportion to its pixel count, about `target_strips` in all.
fn split_region_into_strips(
    region: &DesktopRegion,
    total_pixels: i64,
    target_strips: usize,
) -> Vec<DesktopRect> {
    let mut strips = Vec::with_capacity(target_strips + 4);
    let target = i64::try_from(target_strips).unwrap_or(i64::MAX);
    for rect in region.iter() {
        let rect_pixels = i64::from(rect_width(&rect)) * i64::from(rect_height(&rect));
        let num_strips = (rect_pixels * target + total_pixels - 1) / total_pixels;
        append_rect_strips(
            &rect,
            i32::try_from(num_strips).unwrap_or(i32::MAX),
            &mut strips,
        );
    }
    strips
}

/// `RunStripsInParallel()`, run in order on this thread. The strips are
/// disjoint, so the result is the same as on several workers.
fn run_strips_in_order(strips: &[DesktopRect], mut convert_rect: impl FnMut(&DesktopRect)) {
    for strip in strips {
        convert_rect(strip);
    }
}

/// `GetBoundingRect()`: the smallest rect that contains `region`. An empty
/// region gives an empty rect.
pub fn get_bounding_rect(region: &DesktopRegion) -> DesktopRect {
    let mut bound = DesktopRect::default();
    for rect in region.iter() {
        rect_union_with(&mut bound, &rect);
    }
    bound
}

/// `ConvertDesktopFrameRectToYuv()`: converts `rect` of the ARGB `frame` into
/// the planes of `dst`, which are I444 when `is_i444` and I420 otherwise. For
/// I420 the top-left corner of `rect` must be even.
///
/// # Panics
///
/// Panics if `frame` is not ARGB, or if a plane is too short for `rect`, as the
/// C++ `subspan()` checks.
pub fn convert_desktop_frame_rect_to_yuv<F, L>(
    lib: &L,
    frame: &F,
    rect: &DesktopRect,
    is_i444: bool,
    dst: &mut I420Mut<'_>,
) where
    F: DesktopFrame + ?Sized,
    L: Libyuv + ?Sized,
{
    if rect_is_empty(rect) {
        return;
    }
    assert_eq!(frame.pixel_format(), FOURCC_ARGB, "frame must be ARGB");
    debug_assert!(rect_contains_rect(&rect_make_size(&frame.size()), rect));
    let src = PlaneRef {
        data: frame.frame_data_at_pos(rect_top_left(rect)),
        stride: to_usize(frame.stride()),
    };
    let width = to_usize(rect_width(rect));
    let height = to_usize(rect_height(rect));
    let top = to_usize(rect.top);
    let left = to_usize(rect.left);
    let y_offset = dst.y.stride * top + left;
    let (u_offset, v_offset) = if is_i444 {
        (dst.u.stride * top + left, dst.v.stride * top + left)
    } else {
        debug_assert_eq!(rect.left % 2, 0);
        debug_assert_eq!(rect.top % 2, 0);
        (
            dst.u.stride * (top / 2) + left / 2,
            dst.v.stride * (top / 2) + left / 2,
        )
    };
    let out = I420Mut {
        y: plane_from(&mut dst.y, y_offset),
        u: plane_from(&mut dst.u, u_offset),
        v: plane_from(&mut dst.v, v_offset),
    };
    if is_i444 {
        lib.argb_to_i444(src, out, width, height);
    } else {
        lib.argb_to_i420(src, out, width, height);
    }
}

/// `GetRowAlignedRegion()`: widens each rect of `region` to SIMD row-alignment
/// boundaries, clipped to `frame_width`, and merges the overlaps.
pub fn get_row_aligned_region(region: &DesktopRegion, frame_width: i32) -> DesktopRegion {
    let mut aligned_region = DesktopRegion::new();
    for rect in region.iter() {
        aligned_region.add_rect(&get_row_aligned_rect(&rect, frame_width));
    }
    aligned_region
}

/// `ConvertDesktopFrameRegionToYuv()`: converts the rects of `region`, after
/// widening them with [`get_row_aligned_region`], from the ARGB `frame` into the
/// planes of `dst`.
///
/// # Panics
///
/// Panics as [`convert_desktop_frame_rect_to_yuv`] does.
pub fn convert_desktop_frame_region_to_yuv<F, L>(
    lib: &L,
    frame: &F,
    region: &DesktopRegion,
    is_i444: bool,
    dst: &mut I420Mut<'_>,
) where
    F: DesktopFrame + ?Sized,
    L: Libyuv + ?Sized,
{
    let aligned_region = get_row_aligned_region(region, frame.size().width);
    let yuv_pixels = get_region_pixel_count(&aligned_region);
    let max_workers = get_max_parallel_workers(yuv_pixels);
    if max_workers > 1 {
        let strips = split_region_into_strips(&aligned_region, yuv_pixels, max_workers * 2);
        if strips.len() > 1 {
            run_strips_in_order(&strips, |strip| {
                convert_desktop_frame_rect_to_yuv(lib, frame, strip, is_i444, dst);
            });
            return;
        }
    }
    for rect in aligned_region.iter() {
        convert_desktop_frame_rect_to_yuv(lib, frame, &rect, is_i444, dst);
    }
}

/// Converts one strip of the frame to NV12.
fn convert_strip_to_nv12<F, L>(lib: &L, frame: &F, rect: &DesktopRect, dst: &mut Nv12Mut<'_>)
where
    F: DesktopFrame + ?Sized,
    L: Libyuv + ?Sized,
{
    debug_assert_eq!(rect.left, 0);
    debug_assert_eq!(rect.top % 2, 0);
    let top = to_usize(rect.top);
    let src = PlaneRef {
        data: frame.frame_data_at_pos(rect_top_left(rect)),
        stride: to_usize(frame.stride()),
    };
    let y_offset = dst.y.stride * top;
    let uv_offset = dst.uv.stride * (top / 2);
    let out = Nv12Mut {
        y: plane_from(&mut dst.y, y_offset),
        uv: plane_from(&mut dst.uv, uv_offset),
    };
    lib.argb_to_nv12(
        src,
        out,
        to_usize(rect_width(rect)),
        to_usize(rect_height(rect)),
    );
}

/// `ConvertDesktopFrameToNv12()`: converts the whole ARGB `frame` into the Y
/// plane and the interleaved UV plane of `dst`. An empty frame is a no-op.
///
/// # Panics
///
/// Panics if `frame` is not ARGB, if a stride is too small for the frame, or if
/// a plane is too short, as the C++ `CHECK`s do.
pub fn convert_desktop_frame_to_nv12<F, L>(lib: &L, frame: &F, dst: &mut Nv12Mut<'_>)
where
    F: DesktopFrame + ?Sized,
    L: Libyuv + ?Sized,
{
    let size = frame.size();
    if desktop_size_is_empty(&size) {
        return;
    }
    assert_eq!(frame.pixel_format(), FOURCC_ARGB, "frame must be ARGB");
    let width = to_usize(size.width);
    let height = to_usize(size.height);
    let uv_rows = height.div_ceil(2);
    let uv_row_bytes = width.div_ceil(2) * 2;
    assert!(dst.y.stride >= width, "y stride is too small");
    assert!(dst.uv.stride >= uv_row_bytes, "uv stride is too small");
    assert!(
        dst.y.data.len() >= dst.y.stride * (height - 1) + width,
        "y plane is too short"
    );
    assert!(
        dst.uv.data.len() >= dst.uv.stride * (uv_rows - 1) + uv_row_bytes,
        "uv plane is too short"
    );

    let full_rect = rect_make_size(&size);
    let pixels = i64::from(size.width) * i64::from(size.height);
    let max_workers = get_max_parallel_workers(pixels);
    if max_workers > 1 {
        let strips = split_rect_into_strips(&full_rect, max_workers * 2);
        if strips.len() > 1 {
            run_strips_in_order(&strips, |strip| {
                convert_strip_to_nv12(lib, frame, strip, dst)
            });
            return;
        }
    }
    convert_strip_to_nv12(lib, frame, &full_rect, dst);
}

/// Converts one strip of planar YUV to the ARGB or ABGR `rgb_frame`.
fn convert_strip_to_rgb<F, L>(
    lib: &L,
    yuv: YuvRef<'_>,
    is_i444: bool,
    output_fourcc: FourCc,
    rect: &DesktopRect,
    rgb_frame: &mut F,
) where
    F: DesktopFrame + ?Sized,
    L: Libyuv + ?Sized,
{
    debug_assert_eq!(rect.left, 0);
    debug_assert!(is_i444 || rect.top % 2 == 0);
    let top = to_usize(rect.top);
    let uv_top = if is_i444 { top } else { top / 2 };
    let src = YuvRef {
        y: plane_ref_from(yuv.y, yuv.y.stride * top),
        u: plane_ref_from(yuv.u, yuv.u.stride * uv_top),
        v: plane_ref_from(yuv.v, yuv.v.stride * uv_top),
    };
    let rgb_stride = to_usize(rgb_frame.stride());
    let dst = PlaneMut {
        data: rgb_frame.frame_data_at_pos_mut(rect_top_left(rect)),
        stride: rgb_stride,
    };
    let width = to_usize(rect_width(rect));
    let height = to_usize(rect_height(rect));
    match (output_fourcc, is_i444) {
        (FOURCC_ARGB, true) => lib.i444_to_argb(src, dst, width, height),
        (FOURCC_ARGB, false) => lib.i420_to_argb(src, dst, width, height),
        (FOURCC_ABGR, true) => lib.i444_to_abgr(src, dst, width, height),
        (FOURCC_ABGR, false) => lib.i420_to_abgr(src, dst, width, height),
        _ => {}
    }
}

/// `ConvertYuvToDesktopFrame()`: converts the planes of `yuv`, which are I444
/// when `is_i444` and I420 otherwise, into `rgb_frame`. The output is ARGB when
/// `output_fourcc` is [`FOURCC_ARGB`] and ABGR when it is [`FOURCC_ABGR`]. An
/// empty frame is a no-op.
///
/// # Panics
///
/// Panics if `rgb_frame` has no buffer, if `output_fourcc` is neither ARGB nor
/// ABGR (`NOTREACHED`), or if a stride or plane is too small, as the C++
/// `CHECK`s do.
pub fn convert_yuv_to_desktop_frame<F, L>(
    lib: &L,
    yuv: YuvRef<'_>,
    is_i444: bool,
    output_fourcc: FourCc,
    rgb_frame: &mut F,
) where
    F: DesktopFrame + ?Sized,
    L: Libyuv + ?Sized,
{
    let size = rgb_frame.size();
    if desktop_size_is_empty(&size) {
        return;
    }
    assert!(rgb_frame.data().is_some(), "rgb_frame has no buffer");
    assert!(
        output_fourcc == FOURCC_ARGB || output_fourcc == FOURCC_ABGR,
        "output_fourcc must be ARGB or ABGR"
    );
    let width = to_usize(size.width);
    let height = to_usize(size.height);
    let uv_width = if is_i444 { width } else { width.div_ceil(2) };
    let uv_height = if is_i444 { height } else { height.div_ceil(2) };
    assert!(
        i64::from(rgb_frame.stride()) >= i64::from(size.width) * i64::from(BYTES_PER_PIXEL),
        "rgb stride is too small"
    );
    assert!(yuv.y.stride >= width, "y stride is too small");
    assert!(yuv.u.stride >= uv_width, "u stride is too small");
    assert!(yuv.v.stride >= uv_width, "v stride is too small");
    assert!(
        yuv.y.data.len() >= yuv.y.stride * (height - 1) + width,
        "y plane is too short"
    );
    assert!(
        yuv.u.data.len() >= yuv.u.stride * (uv_height - 1) + uv_width,
        "u plane is too short"
    );
    assert!(
        yuv.v.data.len() >= yuv.v.stride * (uv_height - 1) + uv_width,
        "v plane is too short"
    );

    let full_rect = rect_make_size(&size);
    let pixels = i64::from(size.width) * i64::from(size.height);
    let max_workers = get_max_parallel_workers(pixels);
    if max_workers > 1 {
        let strips = split_rect_into_strips(&full_rect, max_workers * 2);
        if strips.len() > 1 {
            run_strips_in_order(&strips, |strip| {
                convert_strip_to_rgb(lib, yuv, is_i444, output_fourcc, strip, rgb_frame);
            });
            return;
        }
    }
    convert_strip_to_rgb(lib, yuv, is_i444, output_fourcc, &full_rect, rgb_frame);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_region::rect_make_wh;

    #[test]
    fn strips_are_disjoint_and_cover_the_rect() {
        let rect = rect_make_wh(64, 100);
        let strips = split_rect_into_strips(&rect, 4);
        assert!(strips.len() > 1);
        assert_eq!(strips.first().map(|s| s.top), Some(0));
        assert_eq!(strips.last().map(|s| s.bottom), Some(100));
        for pair in strips.windows(2) {
            assert_eq!(pair[0].bottom, pair[1].top);
            assert_eq!(pair[1].top % 2, 0);
        }
    }

    #[test]
    fn small_conversions_use_one_worker() {
        assert_eq!(get_max_parallel_workers(1000), 1);
    }

    #[test]
    fn cpu_cap_override_is_restored_on_drop() {
        {
            let _cap = ScopedParallelConversionCpuCapForTesting::new(2);
            assert_eq!(PARALLEL_CPU_CAP_OVERRIDE.with(Cell::get), 2);
        }
        assert_eq!(PARALLEL_CPU_CAP_OVERRIDE.with(Cell::get), 0);
    }

    #[test]
    fn bounding_rect_of_two_rects() {
        let mut region = DesktopRegion::new();
        region.add_rect(&desktop_rect_make_ltrb(10, 20, 30, 40));
        region.add_rect(&desktop_rect_make_ltrb(5, 50, 60, 80));
        assert_eq!(
            get_bounding_rect(&region),
            desktop_rect_make_ltrb(5, 20, 60, 80)
        );
        assert!(rect_is_empty(&get_bounding_rect(&DesktopRegion::new())));
    }
}

#[cfg(test)]
mod conversion_tests {
    use super::*;
    use crate::desktop_frame::FourCc;
    use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;
    use gpu_command_buffer_s6::cpu_utils::ScopedSimdMemoryAlignmentForTesting;
    use remoting_base_s3::util::desktop_rect_make_ltrb;

    /// A libyuv that counts its calls and writes nothing. The tests check which
    /// conversions the crate asks for.
    #[derive(Default)]
    struct CountingYuv {
        calls: Cell<usize>,
    }

    impl CountingYuv {
        fn count(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    impl Libyuv for CountingYuv {
        fn argb_to_i420(
            &self,
            _src: PlaneRef<'_>,
            _dst: I420Mut<'_>,
            _width: usize,
            _height: usize,
        ) {
            self.count();
        }

        fn argb_to_i444(
            &self,
            _src: PlaneRef<'_>,
            _dst: I420Mut<'_>,
            _width: usize,
            _height: usize,
        ) {
            self.count();
        }

        fn argb_to_nv12(
            &self,
            _src: PlaneRef<'_>,
            _dst: Nv12Mut<'_>,
            _width: usize,
            _height: usize,
        ) {
            self.count();
        }

        fn i420_to_argb(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
            self.count();
        }

        fn i420_to_abgr(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
            self.count();
        }

        fn i444_to_argb(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
            self.count();
        }

        fn i444_to_abgr(
            &self,
            _src: YuvRef<'_>,
            _dst: PlaneMut<'_>,
            _width: usize,
            _height: usize,
        ) {
            self.count();
        }
    }

    struct TestFrame {
        size: DesktopSize,
        data: Option<Vec<u8>>,
    }

    impl DesktopFrame for TestFrame {
        fn size(&self) -> DesktopSize {
            self.size.clone()
        }

        fn stride(&self) -> i32 {
            self.size.width * BYTES_PER_PIXEL
        }

        fn pixel_format(&self) -> FourCc {
            FOURCC_ARGB
        }

        fn updated_region(&self) -> &DesktopRegion {
            static EMPTY: std::sync::OnceLock<DesktopRegion> = std::sync::OnceLock::new();
            EMPTY.get_or_init(DesktopRegion::new)
        }

        fn data(&self) -> Option<&[u8]> {
            self.data.as_deref()
        }

        fn data_mut(&mut self) -> Option<&mut [u8]> {
            self.data.as_deref_mut()
        }
    }

    const SENTINEL: u8 = 0xaa;

    #[test]
    fn convert_rect_of_an_empty_rect_is_a_no_op() {
        let frame = TestFrame {
            size: DesktopSize {
                width: 16,
                height: 16,
            },
            data: Some(vec![0; 16 * 16 * 4]),
        };
        let mut y = vec![SENTINEL; 16 * 16];
        let mut u = vec![SENTINEL; 16 * 16];
        let mut v = vec![SENTINEL; 16 * 16];
        let mut dst = I420Mut {
            y: PlaneMut {
                data: &mut y,
                stride: 16,
            },
            u: PlaneMut {
                data: &mut u,
                stride: 8,
            },
            v: PlaneMut {
                data: &mut v,
                stride: 8,
            },
        };
        let lib = CountingYuv::default();
        convert_desktop_frame_rect_to_yuv(&lib, &frame, &DesktopRect::default(), false, &mut dst);
        assert_eq!(lib.calls.get(), 0);
        assert!(y.iter().all(|&b| b == SENTINEL));
    }

    #[test]
    fn convert_to_nv12_of_an_empty_frame_is_a_no_op() {
        let frame = TestFrame {
            size: DesktopSize {
                width: 0,
                height: 0,
            },
            data: None,
        };
        let mut y = vec![SENTINEL; 16];
        let mut uv = vec![SENTINEL; 16];
        let mut dst = Nv12Mut {
            y: PlaneMut {
                data: &mut y,
                stride: 16,
            },
            uv: PlaneMut {
                data: &mut uv,
                stride: 16,
            },
        };
        let lib = CountingYuv::default();
        convert_desktop_frame_to_nv12(&lib, &frame, &mut dst);
        assert_eq!(lib.calls.get(), 0);
        assert_eq!(y, vec![SENTINEL; 16]);
        assert_eq!(uv, vec![SENTINEL; 16]);
    }

    #[test]
    fn convert_yuv_to_desktop_frame_of_an_empty_frame_is_a_no_op() {
        let mut rgb = TestFrame {
            size: DesktopSize {
                width: 0,
                height: 0,
            },
            data: None,
        };
        let plane = [SENTINEL; 16];
        let yuv = YuvRef {
            y: PlaneRef {
                data: &plane,
                stride: 16,
            },
            u: PlaneRef {
                data: &plane,
                stride: 16,
            },
            v: PlaneRef {
                data: &plane,
                stride: 16,
            },
        };
        let lib = CountingYuv::default();
        convert_yuv_to_desktop_frame(&lib, yuv, false, FOURCC_ARGB, &mut rgb);
        assert_eq!(lib.calls.get(), 0);
    }

    #[test]
    fn get_row_aligned_region_coalesces_overlapping_widened_rects() {
        for align in [16, 32, 64] {
            let _scoped = ScopedSimdMemoryAlignmentForTesting::new(align);
            let width = align * 2;
            // The two rects are disjoint, but once their X-ranges are widened to
            // `[0, align)` they overlap on rows `y:[6, 12)` and coalesce.
            let mut region = DesktopRegion::new();
            region.add_rect(&desktop_rect_make_ltrb(2, 4, 6, 12));
            region.add_rect(&desktop_rect_make_ltrb(10, 6, 14, 14));

            let aligned_region = get_row_aligned_region(&region, width);
            let expected = desktop_rect_make_ltrb(0, 4, align, 14);
            assert!(
                aligned_region.equals(&DesktopRegion::from_rect(&expected)),
                "align {align}"
            );
            let rects: Vec<DesktopRect> = aligned_region.iter().collect();
            assert_eq!(rects, vec![expected], "align {align}");
        }
    }

    #[test]
    fn get_row_aligned_region_coalesces_abutting_clipped_widened_rects() {
        for align in [16, 32, 64] {
            let _scoped = ScopedSimdMemoryAlignmentForTesting::new(align);
            let mut region = DesktopRegion::new();
            region.add_rect(&desktop_rect_make_ltrb(2, 4, 6, 14));
            region.add_rect(&desktop_rect_make_ltrb(align + 2, 4, align + 6, 14));
            let expected = DesktopRegion::from_rect(&desktop_rect_make_ltrb(0, 4, align + 8, 14));
            assert!(
                get_row_aligned_region(&region, align + 8).equals(&expected),
                "align {align}"
            );
        }
    }

    // The tests below are ported from `utils_unittest.cc`. They use `RealYuv`,
    // which converts the pixels, and compare the output of the crate with the
    // output of the same conversion on whole frames or on single rects.

    /// A libyuv that converts the pixels. Chroma is point-sampled: the chroma
    /// of a 2x2 block (or of one pixel for I444) comes from its top-left pixel.
    /// The tests compare sub-rects and strips with whole-frame calls of this
    /// same function, so only the crate's offsets, strides and strips are
    /// checked.
    struct RealYuv;

    fn clamp_u8(value: i32) -> u8 {
        value.clamp(0, 255) as u8
    }

    fn rgb_to_y(r: i32, g: i32, b: i32) -> u8 {
        clamp_u8(((66 * r + 129 * g + 25 * b + 128) >> 8) + 16)
    }

    fn rgb_to_u(r: i32, g: i32, b: i32) -> u8 {
        clamp_u8(((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128)
    }

    fn rgb_to_v(r: i32, g: i32, b: i32) -> u8 {
        clamp_u8(((112 * r - 94 * g - 18 * b + 128) >> 8) + 128)
    }

    fn yuv_to_rgb(y: i32, u: i32, v: i32) -> (u8, u8, u8) {
        let c = y - 16;
        let d = u - 128;
        let e = v - 128;
        (
            clamp_u8((298 * c + 409 * e + 128) >> 8),
            clamp_u8((298 * c - 100 * d - 208 * e + 128) >> 8),
            clamp_u8((298 * c + 516 * d + 128) >> 8),
        )
    }

    /// The red, green and blue of the ARGB pixel at (`x`, `y`). ARGB bytes in
    /// memory are blue, green, red, alpha.
    fn argb_rgb(src: &PlaneRef<'_>, x: usize, y: usize) -> (i32, i32, i32) {
        let offset = y * src.stride + 4 * x;
        let p = &src.data[offset..offset + 4];
        (i32::from(p[2]), i32::from(p[1]), i32::from(p[0]))
    }

    fn write_argb_luma(src: &PlaneRef<'_>, y: &mut PlaneMut<'_>, width: usize, height: usize) {
        for row in 0..height {
            for col in 0..width {
                let (r, g, b) = argb_rgb(src, col, row);
                y.data[row * y.stride + col] = rgb_to_y(r, g, b);
            }
        }
    }

    /// Planar chroma with one sample per `sub` by `sub` pixels: 2 for I420,
    /// 1 for I444.
    fn write_argb_chroma(
        src: &PlaneRef<'_>,
        u: &mut PlaneMut<'_>,
        v: &mut PlaneMut<'_>,
        width: usize,
        height: usize,
        sub: usize,
    ) {
        for row in (0..height).step_by(sub) {
            for col in (0..width).step_by(sub) {
                let (r, g, b) = argb_rgb(src, col, row);
                let (cy, cx) = (row / sub, col / sub);
                u.data[cy * u.stride + cx] = rgb_to_u(r, g, b);
                v.data[cy * v.stride + cx] = rgb_to_v(r, g, b);
            }
        }
    }

    /// Interleaved UV chroma of NV12, one pair per 2x2 block.
    fn write_argb_nv12_chroma(
        src: &PlaneRef<'_>,
        uv: &mut PlaneMut<'_>,
        width: usize,
        height: usize,
    ) {
        for row in (0..height).step_by(2) {
            for col in (0..width).step_by(2) {
                let (r, g, b) = argb_rgb(src, col, row);
                let offset = (row / 2) * uv.stride + 2 * (col / 2);
                uv.data[offset] = rgb_to_u(r, g, b);
                uv.data[offset + 1] = rgb_to_v(r, g, b);
            }
        }
    }

    /// Writes ARGB or ABGR pixels of the I420 or I444 planes `src`.
    fn yuv_to_rgb_planes(
        src: &YuvRef<'_>,
        dst: &mut PlaneMut<'_>,
        width: usize,
        height: usize,
        is_i444: bool,
        abgr: bool,
    ) {
        for row in 0..height {
            for col in 0..width {
                let (cy, cx) = if is_i444 {
                    (row, col)
                } else {
                    (row / 2, col / 2)
                };
                let y = i32::from(src.y.data[row * src.y.stride + col]);
                let u = i32::from(src.u.data[cy * src.u.stride + cx]);
                let v = i32::from(src.v.data[cy * src.v.stride + cx]);
                let (r, g, b) = yuv_to_rgb(y, u, v);
                let o = row * dst.stride + 4 * col;
                if abgr {
                    dst.data[o..o + 4].copy_from_slice(&[r, g, b, 255]);
                } else {
                    dst.data[o..o + 4].copy_from_slice(&[b, g, r, 255]);
                }
            }
        }
    }

    impl Libyuv for RealYuv {
        fn argb_to_i420(
            &self,
            src: PlaneRef<'_>,
            mut dst: I420Mut<'_>,
            width: usize,
            height: usize,
        ) {
            write_argb_luma(&src, &mut dst.y, width, height);
            write_argb_chroma(&src, &mut dst.u, &mut dst.v, width, height, 2);
        }

        fn argb_to_i444(
            &self,
            src: PlaneRef<'_>,
            mut dst: I420Mut<'_>,
            width: usize,
            height: usize,
        ) {
            write_argb_luma(&src, &mut dst.y, width, height);
            write_argb_chroma(&src, &mut dst.u, &mut dst.v, width, height, 1);
        }

        fn argb_to_nv12(
            &self,
            src: PlaneRef<'_>,
            mut dst: Nv12Mut<'_>,
            width: usize,
            height: usize,
        ) {
            write_argb_luma(&src, &mut dst.y, width, height);
            write_argb_nv12_chroma(&src, &mut dst.uv, width, height);
        }

        fn i420_to_argb(
            &self,
            src: YuvRef<'_>,
            mut dst: PlaneMut<'_>,
            width: usize,
            height: usize,
        ) {
            yuv_to_rgb_planes(&src, &mut dst, width, height, false, false);
        }

        fn i420_to_abgr(
            &self,
            src: YuvRef<'_>,
            mut dst: PlaneMut<'_>,
            width: usize,
            height: usize,
        ) {
            yuv_to_rgb_planes(&src, &mut dst, width, height, false, true);
        }

        fn i444_to_argb(
            &self,
            src: YuvRef<'_>,
            mut dst: PlaneMut<'_>,
            width: usize,
            height: usize,
        ) {
            yuv_to_rgb_planes(&src, &mut dst, width, height, true, false);
        }

        fn i444_to_abgr(
            &self,
            src: YuvRef<'_>,
            mut dst: PlaneMut<'_>,
            width: usize,
            height: usize,
        ) {
            yuv_to_rgb_planes(&src, &mut dst, width, height, true, true);
        }
    }

    /// `FillPatternFrame()`: an ARGB frame with spatially varying pixels.
    fn pattern_frame(width: i32, height: i32) -> TestFrame {
        let (w, h) = (width as usize, height as usize);
        let row_bytes = w * 4;
        let mut data = vec![0u8; row_bytes * h];
        for y in 0..h {
            for x in 0..w {
                let o = y * row_bytes + x * 4;
                data[o] = ((x * 7 + y * 13) & 0xff) as u8;
                data[o + 1] = ((x * 17 + y * 5 + 40) & 0xff) as u8;
                data[o + 2] = ((x * 3 + y * 23 + 80) & 0xff) as u8;
                data[o + 3] = 0xff;
            }
        }
        TestFrame {
            size: DesktopSize { width, height },
            data: Some(data),
        }
    }

    fn blank_frame(width: i32, height: i32) -> TestFrame {
        let len = (width as usize) * (height as usize) * 4;
        TestFrame {
            size: DesktopSize { width, height },
            data: Some(vec![0; len]),
        }
    }

    fn src_of(frame: &TestFrame) -> PlaneRef<'_> {
        PlaneRef {
            data: frame.data.as_deref().unwrap_or(&[]),
            stride: frame.stride() as usize,
        }
    }

    fn frame_bytes(frame: &TestFrame) -> Vec<u8> {
        frame.data.clone().unwrap_or_default()
    }

    fn i420_out<'a>(
        y: &'a mut [u8],
        y_stride: usize,
        u: &'a mut [u8],
        u_stride: usize,
        v: &'a mut [u8],
        v_stride: usize,
    ) -> I420Mut<'a> {
        I420Mut {
            y: PlaneMut {
                data: y,
                stride: y_stride,
            },
            u: PlaneMut {
                data: u,
                stride: u_stride,
            },
            v: PlaneMut {
                data: v,
                stride: v_stride,
            },
        }
    }

    fn nv12_out<'a>(
        y: &'a mut [u8],
        y_stride: usize,
        uv: &'a mut [u8],
        uv_stride: usize,
    ) -> Nv12Mut<'a> {
        Nv12Mut {
            y: PlaneMut {
                data: y,
                stride: y_stride,
            },
            uv: PlaneMut {
                data: uv,
                stride: uv_stride,
            },
        }
    }

    fn yuv_in<'a>(
        y: &'a [u8],
        y_stride: usize,
        u: &'a [u8],
        u_stride: usize,
        v: &'a [u8],
        v_stride: usize,
    ) -> YuvRef<'a> {
        YuvRef {
            y: PlaneRef {
                data: y,
                stride: y_stride,
            },
            u: PlaneRef {
                data: u,
                stride: u_stride,
            },
            v: PlaneRef {
                data: v,
                stride: v_stride,
            },
        }
    }

    /// Whether the pixel (`x`, `y`) is inside `rect`.
    fn in_rect(rect: &DesktopRect, x: usize, y: usize) -> bool {
        let (x, y) = (x as i32, y as i32);
        x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
    }

    /// The sample values `(i * step) % modulus + base`, as the YUV planes of the
    /// C++ tests are filled.
    fn pattern_plane(len: usize, step: usize, modulus: usize, base: usize) -> Vec<u8> {
        (0..len)
            .map(|i| (base + (i * step) % modulus) as u8)
            .collect()
    }

    #[test]
    fn rect_to_yuv_i420_sub_rect_and_strides() {
        let frame = pattern_frame(32, 24);
        let (ys, us, vs) = (40_usize, 24_usize, 28_usize);
        let mut ref_y = vec![0; ys * 24];
        let mut ref_u = vec![0; us * 12];
        let mut ref_v = vec![0; vs * 12];
        RealYuv.argb_to_i420(
            src_of(&frame),
            i420_out(&mut ref_y, ys, &mut ref_u, us, &mut ref_v, vs),
            32,
            24,
        );

        let mut act_y = vec![SENTINEL; ys * 24];
        let mut act_u = vec![SENTINEL; us * 12];
        let mut act_v = vec![SENTINEL; vs * 12];
        let sub = desktop_rect_make_ltrb(4, 6, 20, 18);
        convert_desktop_frame_rect_to_yuv(
            &RealYuv,
            &frame,
            &sub,
            false,
            &mut i420_out(&mut act_y, ys, &mut act_u, us, &mut act_v, vs),
        );

        for y in 0..24 {
            for x in 0..ys {
                let idx = y * ys + x;
                let expected = if in_rect(&sub, x, y) {
                    ref_y[idx]
                } else {
                    SENTINEL
                };
                assert_eq!(act_y[idx], expected, "Y at ({x}, {y})");
            }
        }
        for uv_y in 0..12 {
            let in_y = uv_y as i32 >= sub.top / 2 && (uv_y as i32) < sub.bottom / 2;
            for (plane_name, stride, act, reference) in
                [("U", us, &act_u, &ref_u), ("V", vs, &act_v, &ref_v)]
            {
                for uv_x in 0..stride {
                    let idx = uv_y * stride + uv_x;
                    let inside =
                        in_y && uv_x as i32 >= sub.left / 2 && (uv_x as i32) < sub.right / 2;
                    let expected = if inside { reference[idx] } else { SENTINEL };
                    assert_eq!(act[idx], expected, "{plane_name} at ({uv_x}, {uv_y})");
                }
            }
        }
    }

    #[test]
    fn rect_to_yuv_i444_sub_rect_and_strides() {
        let frame = pattern_frame(24, 20);
        let (ys, us, vs) = (32_usize, 36_usize, 40_usize);
        let mut ref_y = vec![0; ys * 20];
        let mut ref_u = vec![0; us * 20];
        let mut ref_v = vec![0; vs * 20];
        RealYuv.argb_to_i444(
            src_of(&frame),
            i420_out(&mut ref_y, ys, &mut ref_u, us, &mut ref_v, vs),
            24,
            20,
        );

        let mut act_y = vec![SENTINEL; ys * 20];
        let mut act_u = vec![SENTINEL; us * 20];
        let mut act_v = vec![SENTINEL; vs * 20];
        let sub = desktop_rect_make_ltrb(3, 5, 19, 17);
        convert_desktop_frame_rect_to_yuv(
            &RealYuv,
            &frame,
            &sub,
            true,
            &mut i420_out(&mut act_y, ys, &mut act_u, us, &mut act_v, vs),
        );

        for y in 0..20 {
            for x in 0..24 {
                let inside = in_rect(&sub, x, y);
                let (yi, ui, vi) = (y * ys + x, y * us + x, y * vs + x);
                if inside {
                    assert_eq!(act_y[yi], ref_y[yi]);
                    assert_eq!(act_u[ui], ref_u[ui]);
                    assert_eq!(act_v[vi], ref_v[vi]);
                } else {
                    assert_eq!(act_y[yi], SENTINEL);
                    assert_eq!(act_u[ui], SENTINEL);
                    assert_eq!(act_v[vi], SENTINEL);
                }
            }
        }
    }

    /// The alignments of the C++ `RegionAlignmentTestParam` table, with
    /// whether the output is I444.
    const REGION_ALIGNMENTS: [(i32, bool); 6] = [
        (16, false),
        (32, false),
        (64, false),
        (16, true),
        (32, true),
        (64, true),
    ];

    /// Converts `frame` with the whole-frame libyuv call that matches `is_i444`
    /// into the planes of `out`.
    fn whole_frame_convert(frame: &TestFrame, is_i444: bool, out: I420Mut<'_>) {
        let width = frame.size.width as usize;
        let height = frame.size.height as usize;
        if is_i444 {
            RealYuv.argb_to_i444(src_of(frame), out, width, height);
        } else {
            RealYuv.argb_to_i420(src_of(frame), out, width, height);
        }
    }

    #[test]
    fn region_to_yuv_row_alignment_and_clipping() {
        for (align, is_i444) in REGION_ALIGNMENTS {
            let _scoped = ScopedSimdMemoryAlignmentForTesting::new(align);
            let width = align + 6;
            let height = 16_i32;
            let y_stride = (align * 2) as usize;
            let uv_div: i32 = if is_i444 { 1 } else { 2 };
            let uv_stride = y_stride / uv_div as usize;
            let uv_height = (height / uv_div) as usize;

            let frame = pattern_frame(width, height);
            let mut region = DesktopRegion::new();
            region.add_rect(&desktop_rect_make_ltrb(align + 2, 4, width, 12));
            let expected_aligned = desktop_rect_make_ltrb(align, 4, width, 12);

            let mut ref_y = vec![0; y_stride * height as usize];
            let mut ref_u = vec![0; uv_stride * uv_height];
            let mut ref_v = vec![0; uv_stride * uv_height];
            whole_frame_convert(
                &frame,
                is_i444,
                i420_out(
                    &mut ref_y, y_stride, &mut ref_u, uv_stride, &mut ref_v, uv_stride,
                ),
            );

            let mut act_y = vec![SENTINEL; y_stride * height as usize];
            let mut act_u = vec![SENTINEL; uv_stride * uv_height];
            let mut act_v = vec![SENTINEL; uv_stride * uv_height];
            convert_desktop_frame_region_to_yuv(
                &RealYuv,
                &frame,
                &region,
                is_i444,
                &mut i420_out(
                    &mut act_y, y_stride, &mut act_u, uv_stride, &mut act_v, uv_stride,
                ),
            );

            for y in 0..height as usize {
                for x in 0..y_stride {
                    let idx = y * y_stride + x;
                    let expected = if in_rect(&expected_aligned, x, y) {
                        ref_y[idx]
                    } else {
                        SENTINEL
                    };
                    assert_eq!(act_y[idx], expected, "align {align} Y at ({x}, {y})");
                }
            }
            for uv_y in 0..uv_height {
                let in_y = uv_y as i32 >= expected_aligned.top / uv_div
                    && (uv_y as i32) < expected_aligned.bottom / uv_div;
                for uv_x in 0..uv_stride {
                    let idx = uv_y * uv_stride + uv_x;
                    let inside = in_y
                        && uv_x as i32 >= expected_aligned.left / uv_div
                        && (uv_x as i32) < expected_aligned.right / uv_div;
                    let (u_expected, v_expected) = if inside {
                        (ref_u[idx], ref_v[idx])
                    } else {
                        (SENTINEL, SENTINEL)
                    };
                    assert_eq!(
                        act_u[idx], u_expected,
                        "align {align} U at ({uv_x}, {uv_y})"
                    );
                    assert_eq!(
                        act_v[idx], v_expected,
                        "align {align} V at ({uv_x}, {uv_y})"
                    );
                }
            }
        }
    }

    #[test]
    fn region_to_yuv_overlapping_aligned_rects_produce_correct_output() {
        for (align, is_i444) in REGION_ALIGNMENTS {
            let _scoped = ScopedSimdMemoryAlignmentForTesting::new(align);
            let width = align * 2;
            let height = 16_i32;
            let y_stride = width as usize;
            let uv_div = if is_i444 { 1 } else { 2 };
            let uv_stride = width as usize / uv_div;
            let uv_height = height as usize / uv_div;

            let frame = pattern_frame(width, height);
            let mut region = DesktopRegion::new();
            region.add_rect(&desktop_rect_make_ltrb(2, 4, 6, 12));
            region.add_rect(&desktop_rect_make_ltrb(10, 6, 14, 14));

            let mut act_y = vec![SENTINEL; y_stride * height as usize];
            let mut act_u = vec![SENTINEL; uv_stride * uv_height];
            let mut act_v = vec![SENTINEL; uv_stride * uv_height];
            convert_desktop_frame_region_to_yuv(
                &RealYuv,
                &frame,
                &region,
                is_i444,
                &mut i420_out(
                    &mut act_y, y_stride, &mut act_u, uv_stride, &mut act_v, uv_stride,
                ),
            );

            let mut exp_y = vec![SENTINEL; y_stride * height as usize];
            let mut exp_u = vec![SENTINEL; uv_stride * uv_height];
            let mut exp_v = vec![SENTINEL; uv_stride * uv_height];
            convert_desktop_frame_rect_to_yuv(
                &RealYuv,
                &frame,
                &desktop_rect_make_ltrb(0, 4, align, 14),
                is_i444,
                &mut i420_out(
                    &mut exp_y, y_stride, &mut exp_u, uv_stride, &mut exp_v, uv_stride,
                ),
            );

            assert_eq!(act_y, exp_y, "align {align}");
            assert_eq!(act_u, exp_u, "align {align}");
            assert_eq!(act_v, exp_v, "align {align}");
        }
    }

    /// `BuildParallelTestRegion()`: the whole frame, or tall and short rects.
    fn parallel_region(full_frame: bool, width: i32) -> DesktopRegion {
        if full_frame {
            return DesktopRegion::from_rect(&desktop_rect_make_ltrb(0, 0, width, 542));
        }
        let mut region = DesktopRegion::new();
        region.add_rect(&desktop_rect_make_ltrb(0, 0, width, 514));
        region.add_rect(&desktop_rect_make_ltrb(0, 520, width, 524));
        region.add_rect(&desktop_rect_make_ltrb(0, 528, width, 532));
        region.add_rect(&desktop_rect_make_ltrb(0, 536, width, 540));
        region
    }

    #[test]
    fn region_to_yuv_parallel_job_matches_single_pass() {
        // 1024 * 542 = 555,008 pixels, above the parallel threshold. 542 is not
        // divisible by 16, so the strip heights are uneven.
        // (full frame, is_i444, U stride, V stride)
        let cases = [
            (true, false, 576_usize, 608_usize),
            (true, true, 1104, 1120),
            (false, false, 576, 608),
            (false, true, 1104, 1120),
        ];
        for (full_frame, is_i444, u_stride, v_stride) in cases {
            let _cap = ScopedParallelConversionCpuCapForTesting::new(4);
            let (width, height) = (1024_i32, 542_usize);
            let y_stride = 1088_usize;
            let uv_height = if is_i444 { height } else { height / 2 };

            let frame = pattern_frame(width, height as i32);
            let region = parallel_region(full_frame, width);
            let aligned = get_row_aligned_region(&region, width);

            let mut exp_y = vec![SENTINEL; y_stride * height];
            let mut exp_u = vec![SENTINEL; u_stride * uv_height];
            let mut exp_v = vec![SENTINEL; v_stride * uv_height];
            let mut exp_out = i420_out(
                &mut exp_y, y_stride, &mut exp_u, u_stride, &mut exp_v, v_stride,
            );
            for rect in aligned.iter() {
                convert_desktop_frame_rect_to_yuv(&RealYuv, &frame, &rect, is_i444, &mut exp_out);
            }

            let mut act_y = vec![SENTINEL; y_stride * height];
            let mut act_u = vec![SENTINEL; u_stride * uv_height];
            let mut act_v = vec![SENTINEL; v_stride * uv_height];
            convert_desktop_frame_region_to_yuv(
                &RealYuv,
                &frame,
                &region,
                is_i444,
                &mut i420_out(
                    &mut act_y, y_stride, &mut act_u, u_stride, &mut act_v, v_stride,
                ),
            );

            assert_eq!(act_y, exp_y, "full {full_frame} i444 {is_i444} Y");
            assert_eq!(act_u, exp_u, "full {full_frame} i444 {is_i444} U");
            assert_eq!(act_v, exp_v, "full {full_frame} i444 {is_i444} V");
        }
    }

    #[test]
    fn region_to_yuv_completes_when_strips_are_run_in_order() {
        // The C++ test starves the thread pool. Here the strips always run in
        // order, so the test checks the same output with four workers.
        for is_i444 in [false, true] {
            let _cap = ScopedParallelConversionCpuCapForTesting::new(4);
            let (width, height) = (1024_i32, 512_usize);
            let uv_stride = if is_i444 { 1024 } else { 512 };
            let uv_height = if is_i444 { height } else { height / 2 };

            let frame = pattern_frame(width, height as i32);
            let region =
                DesktopRegion::from_rect(&desktop_rect_make_ltrb(0, 0, width, height as i32));

            let mut exp_y = vec![SENTINEL; 1024 * height];
            let mut exp_u = vec![SENTINEL; uv_stride * uv_height];
            let mut exp_v = vec![SENTINEL; uv_stride * uv_height];
            convert_desktop_frame_rect_to_yuv(
                &RealYuv,
                &frame,
                &desktop_rect_make_ltrb(0, 0, width, height as i32),
                is_i444,
                &mut i420_out(
                    &mut exp_y, 1024, &mut exp_u, uv_stride, &mut exp_v, uv_stride,
                ),
            );

            let mut act_y = vec![SENTINEL; 1024 * height];
            let mut act_u = vec![SENTINEL; uv_stride * uv_height];
            let mut act_v = vec![SENTINEL; uv_stride * uv_height];
            convert_desktop_frame_region_to_yuv(
                &RealYuv,
                &frame,
                &region,
                is_i444,
                &mut i420_out(
                    &mut act_y, 1024, &mut act_u, uv_stride, &mut act_v, uv_stride,
                ),
            );

            assert_eq!(act_y, exp_y, "i444 {is_i444} Y");
            assert_eq!(act_u, exp_u, "i444 {is_i444} U");
            assert_eq!(act_v, exp_v, "i444 {is_i444} V");
        }
    }

    #[test]
    fn region_to_yuv_above_threshold_matches_whole_frame() {
        let _cap = ScopedParallelConversionCpuCapForTesting::new(4);
        let (width, height) = (1024_i32, 512_usize);
        let frame = pattern_frame(width, height as i32);
        let region = DesktopRegion::from_rect(&desktop_rect_make_ltrb(0, 0, width, height as i32));

        let mut exp_y = vec![0; 1024 * height];
        let mut exp_u = vec![0; 512 * (height / 2)];
        let mut exp_v = vec![0; 512 * (height / 2)];
        RealYuv.argb_to_i420(
            src_of(&frame),
            i420_out(&mut exp_y, 1024, &mut exp_u, 512, &mut exp_v, 512),
            1024,
            height,
        );

        let mut act_y = vec![0; 1024 * height];
        let mut act_u = vec![0; 512 * (height / 2)];
        let mut act_v = vec![0; 512 * (height / 2)];
        convert_desktop_frame_region_to_yuv(
            &RealYuv,
            &frame,
            &region,
            false,
            &mut i420_out(&mut act_y, 1024, &mut act_u, 512, &mut act_v, 512),
        );
        assert_eq!(act_y, exp_y);
        assert_eq!(act_u, exp_u);
        assert_eq!(act_v, exp_v);
    }

    /// The NV12 frame sizes of the C++ tests: even and odd bounds.
    const NV12_SIZES: [(i32, i32); 2] = [(32, 24), (33, 25)];

    #[test]
    fn nv12_below_threshold_matches_single_pass_with_padded_strides() {
        for (width, height) in NV12_SIZES {
            let (w, h) = (width as usize, height as usize);
            let uv_rows = h.div_ceil(2);
            let uv_row_bytes = w.div_ceil(2) * 2;
            let (ys, uvs) = (48_usize, 56_usize);
            let tight_y = ys * (h - 1) + w;
            let tight_uv = uvs * (uv_rows - 1) + uv_row_bytes;

            let frame = pattern_frame(width, height);
            let mut ref_y = vec![SENTINEL; tight_y];
            let mut ref_uv = vec![SENTINEL; tight_uv];
            RealYuv.argb_to_nv12(
                src_of(&frame),
                nv12_out(&mut ref_y, ys, &mut ref_uv, uvs),
                w,
                h,
            );

            let mut act_y = vec![SENTINEL; tight_y];
            let mut act_uv = vec![SENTINEL; tight_uv];
            convert_desktop_frame_to_nv12(
                &RealYuv,
                &frame,
                &mut nv12_out(&mut act_y, ys, &mut act_uv, uvs),
            );
            assert_eq!(act_y, ref_y, "{width}x{height} Y");
            assert_eq!(act_uv, ref_uv, "{width}x{height} UV");
        }
    }

    #[test]
    fn nv12_parallel_job_matches_single_pass() {
        for (width, height) in [(1024_i32, 542_i32), (1025, 543)] {
            let _cap = ScopedParallelConversionCpuCapForTesting::new(4);
            let (w, h) = (width as usize, height as usize);
            let uv_rows = h.div_ceil(2);
            let uv_row_bytes = w.div_ceil(2) * 2;
            let (ys, uvs) = (1088_usize, 1120_usize);
            let tight_y = ys * (h - 1) + w;
            let tight_uv = uvs * (uv_rows - 1) + uv_row_bytes;

            let frame = pattern_frame(width, height);
            let mut exp_y = vec![SENTINEL; tight_y];
            let mut exp_uv = vec![SENTINEL; tight_uv];
            RealYuv.argb_to_nv12(
                src_of(&frame),
                nv12_out(&mut exp_y, ys, &mut exp_uv, uvs),
                w,
                h,
            );

            let mut act_y = vec![SENTINEL; tight_y];
            let mut act_uv = vec![SENTINEL; tight_uv];
            convert_desktop_frame_to_nv12(
                &RealYuv,
                &frame,
                &mut nv12_out(&mut act_y, ys, &mut act_uv, uvs),
            );
            assert_eq!(act_y, exp_y, "{width}x{height} Y");
            assert_eq!(act_uv, exp_uv, "{width}x{height} UV");
        }
    }

    #[test]
    fn nv12_completes_when_strips_are_run_in_order() {
        // The C++ test starves the thread pool. The strips run in order here,
        // so the output is compared with one whole-frame call.
        let _cap = ScopedParallelConversionCpuCapForTesting::new(4);
        let (width, height) = (1024_i32, 512_usize);
        let frame = pattern_frame(width, height as i32);

        let mut exp_y = vec![0; 1024 * height];
        let mut exp_uv = vec![0; 1024 * (height / 2)];
        RealYuv.argb_to_nv12(
            src_of(&frame),
            nv12_out(&mut exp_y, 1024, &mut exp_uv, 1024),
            1024,
            height,
        );

        let mut act_y = vec![0; 1024 * height];
        let mut act_uv = vec![0; 1024 * (height / 2)];
        convert_desktop_frame_to_nv12(
            &RealYuv,
            &frame,
            &mut nv12_out(&mut act_y, 1024, &mut act_uv, 1024),
        );
        assert_eq!(act_y, exp_y, "Y");
        assert_eq!(act_uv, exp_uv, "UV");
    }

    #[test]
    fn yuv_to_desktop_frame_below_threshold_matches_single_pass() {
        for (width, height) in [(32_i32, 24_i32), (33, 25)] {
            for is_i444 in [false, true] {
                for output_fourcc in [FOURCC_ARGB, FOURCC_ABGR] {
                    let (w, h) = (width as usize, height as usize);
                    let uv_div = if is_i444 { 1 } else { 2 };
                    let uv_w = w.div_ceil(uv_div);
                    let uv_h = h.div_ceil(uv_div);
                    let (ys, us, vs) = (48_usize, 40_usize, 44_usize);
                    let y_plane = pattern_plane((ys * (h - 1)) + w, 7, 210, 16);
                    let u_plane = pattern_plane(us * (uv_h - 1) + uv_w, 11, 200, 24);
                    let v_plane = pattern_plane(vs * (uv_h - 1) + uv_w, 13, 200, 24);
                    let yuv = yuv_in(&y_plane, ys, &u_plane, us, &v_plane, vs);

                    let mut expected = blank_frame(width, height);
                    let abgr = output_fourcc == FOURCC_ABGR;
                    let stride = expected.stride() as usize;
                    let mut dst = PlaneMut {
                        data: expected.data.as_deref_mut().unwrap_or(&mut []),
                        stride,
                    };
                    yuv_to_rgb_planes(&yuv, &mut dst, w, h, is_i444, abgr);

                    let mut actual = blank_frame(width, height);
                    convert_yuv_to_desktop_frame(
                        &RealYuv,
                        yuv,
                        is_i444,
                        output_fourcc,
                        &mut actual,
                    );
                    assert_eq!(
                        frame_bytes(&actual),
                        frame_bytes(&expected),
                        "{width}x{height} i444 {is_i444} abgr {abgr}"
                    );
                }
            }
        }
    }

    #[test]
    fn yuv_to_desktop_frame_parallel_job_matches_single_pass() {
        for (width, height) in [(1024_i32, 542_i32), (1025, 543)] {
            for is_i444 in [false, true] {
                for output_fourcc in [FOURCC_ARGB, FOURCC_ABGR] {
                    let _cap = ScopedParallelConversionCpuCapForTesting::new(4);
                    let (w, h) = (width as usize, height as usize);
                    let uv_div = if is_i444 { 1 } else { 2 };
                    let uv_w = w.div_ceil(uv_div);
                    let uv_h = h.div_ceil(uv_div);
                    let (ys, us, vs) = if is_i444 {
                        (1088_usize, 1104_usize, 1120_usize)
                    } else {
                        (1088, 576, 608)
                    };
                    let y_plane = pattern_plane(ys * (h - 1) + w, 5, 210, 16);
                    let u_plane = pattern_plane(us * (uv_h - 1) + uv_w, 9, 200, 24);
                    let v_plane = pattern_plane(vs * (uv_h - 1) + uv_w, 15, 200, 24);
                    let yuv = yuv_in(&y_plane, ys, &u_plane, us, &v_plane, vs);

                    let abgr = output_fourcc == FOURCC_ABGR;
                    let mut expected = blank_frame(width, height);
                    let stride = expected.stride() as usize;
                    let mut dst = PlaneMut {
                        data: expected.data.as_deref_mut().unwrap_or(&mut []),
                        stride,
                    };
                    yuv_to_rgb_planes(&yuv, &mut dst, w, h, is_i444, abgr);

                    let mut actual = blank_frame(width, height);
                    convert_yuv_to_desktop_frame(
                        &RealYuv,
                        yuv,
                        is_i444,
                        output_fourcc,
                        &mut actual,
                    );
                    assert_eq!(
                        frame_bytes(&actual),
                        frame_bytes(&expected),
                        "{width}x{height} i444 {is_i444} abgr {abgr}"
                    );
                }
            }
        }
    }

    #[test]
    fn yuv_to_desktop_frame_completes_when_strips_are_run_in_order() {
        for is_i444 in [false, true] {
            let _cap = ScopedParallelConversionCpuCapForTesting::new(4);
            let (width, height) = (1024_i32, 512_i32);
            let (w, h) = (1024_usize, 512_usize);
            let y_plane = vec![128_u8; w * h];
            let u_plane = vec![90_u8; if is_i444 { w * h } else { (w / 2) * (h / 2) }];
            let v_plane = vec![180_u8; if is_i444 { w * h } else { (w / 2) * (h / 2) }];
            let uv_stride = if is_i444 { w } else { w / 2 };
            let yuv = yuv_in(&y_plane, w, &u_plane, uv_stride, &v_plane, uv_stride);

            let mut expected = blank_frame(width, height);
            let stride = expected.stride() as usize;
            let mut dst = PlaneMut {
                data: expected.data.as_deref_mut().unwrap_or(&mut []),
                stride,
            };
            yuv_to_rgb_planes(&yuv, &mut dst, w, h, is_i444, false);

            let mut actual = blank_frame(width, height);
            convert_yuv_to_desktop_frame(&RealYuv, yuv, is_i444, FOURCC_ARGB, &mut actual);
            assert_eq!(
                frame_bytes(&actual),
                frame_bytes(&expected),
                "i444 {is_i444}"
            );
        }
    }
}
