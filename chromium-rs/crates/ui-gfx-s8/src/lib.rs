// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `ui/gfx` and related helpers of Chromium, from the second slice.
//!
//! The modules follow the C++ files. Each module names its C++ files in its
//! first doc comment.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ui/gfx/geometry/mojom/geometry_mojom_traits.h`,
//!   `ui/gfx/mojom/native_handle_types_mojom_traits.h`: not in any crate. The
//!   parts that this crate uses are in `geometry_mojom` (private, reads and
//!   writes of `PointF`, `RectF`) and in the trait
//!   `buffer_types_mojom_traits::GpuMemoryBufferPlatformHandleTraits`, which the
//!   caller implements.
//! - `cc/base/math_util.cc` (`MathUtil::MapEnclosedRectWith2dAxisAlignedTransform`):
//!   not in any slice. The overlay test has a copy of the branches it needs.
//! - Logging (`LOG(WARNING)` in `scoped_animation_duration_scale_mode.cc`).
//! - `delegated_ink_unittest.cc`: not in this slice's test list.
//! - `ui::Compositor`, `viz::SurfaceInfo`, `views::Button`, `views::InkDrop`,
//!   `ui::Event`, `aura::Window` and `wm::TooltipObserver`: other slices. They
//!   are associated types of the traits in `compositor_observer`,
//!   `button_controller_delegate` and `corewm_tooltip`.
//! - The `RefCountedFD(int)` and `Impl(int)` constructors of `x/ref_counted_fd`:
//!   they take a raw descriptor and would need `unsafe` to own it. Only the
//!   `OwnedFd` constructor is here.
//!
//! ## Tests not ported
//!
//! - `delegated_ink_unittest.cc`: not in this slice's test list. It tests
//!   `DelegatedInkPoint` (`ui/gfx/delegated_ink_point.cc`), which no crate ports.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Rc<dyn Fn>`, and observer and delegate back references are
//!   `Weak`. Timers are tasks of a `TaskQueue` that the caller supplies.
//! - `ScopedAnimationDurationScaleMode` keeps its globals per thread
//!   (`thread_local!`), not process-wide.
//! - `LinearGradient::get_empty()` returns a shared `&'static` value, which is
//!   read-only. The C++ static is non-const.
//! - `std::clamp` in `resize_utils` is written without its precondition
//!   assertion, and `base::ClampRound` is `f32::round` followed by a saturating
//!   cast, with NaN mapped to zero.
//! - `base::DegToRad` and `base::RadToDeg` are `deg * (PI / 180.0)` and
//!   `rad * (180.0 / PI)`.
//! - The dma-buf ioctl numbers in `dmabuf_uapi` use the generic `_IOC` layout,
//!   which is the x86-64 layout of the kernel headers 6.12. Other architectures,
//!   such as powerpc, use another layout.
//! - `Size::new` is not a `const fn`, so test tables use functions instead of
//!   constants.
//! - `GpuExtraInfo` is the Linux form: `is_gmb_nv12_supported` is always
//!   present.
//! - `SelectionBound` compares its type, visibility and four edges. The rounded
//!   edges are derived from them.
//! - `CompositorObserver::on_compositing_complete_swap_with_new_size` is
//!   included, as for Linux with Ozone X11.

pub mod animation_runner;
pub mod buffer_types_mojom_traits;
pub mod button_controller_delegate;
pub mod compositor_observer;
pub mod corewm_tooltip;
pub mod delegated_ink_metadata;
pub mod delegated_ink_metadata_mojom_traits;
pub mod dmabuf_uapi;
pub mod geometry_mojom;
pub mod gpu_extra_info;
pub mod linear_gradient;
pub mod overlay_transform_utils;
pub mod popup_timer;
pub mod resize_utils;
pub mod rrect_f_mojom_traits;
pub mod scoped_animation_duration_scale_mode;
pub mod selection_bound;
pub mod selection_bound_mojom_traits;
pub mod three_point_cubic_bezier;
pub mod utf16_indexing;
pub mod x_error;
pub mod x_ref_counted_fd;
