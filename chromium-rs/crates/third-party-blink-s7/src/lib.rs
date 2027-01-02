// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Blink files from the `third_party/blink` slice 7.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `third_party/blink/renderer/core/svg/animation/smil_repeat_count.h`:
//!   [`smil_repeat_count`].
//! - `third_party/blink/renderer/modules/xr/xr_session_viewport_scaler.h` and
//!   `.cc`: [`xr_session_viewport_scaler`].
//! - `third_party/blink/renderer/platform/bindings/transform_view.h` and its
//!   unit test: [`transform_view`].
//! - `third_party/blink/renderer/platform/exported/web_time_range.cc`:
//!   [`web_time_range_exported`], as the trait `WebTimeRangesOps`.
//! - `third_party/blink/renderer/platform/fonts/font_fallback_priority.h`:
//!   [`font_fallback_priority`].
//! - `third_party/blink/renderer/platform/graphics/dark_mode_lab_color_space.h`
//!   and its unit test: [`dark_mode_lab_color_space`].
//! - `third_party/blink/renderer/platform/graphics/gpu/dawn_command_serializers.h`
//!   and `.cc`: [`dawn_command_serializers`].
//! - `third_party/blink/renderer/platform/heap/thread_local.h`:
//!   [`heap_thread_local`].
//! - `third_party/blink/renderer/platform/media/buffered_data_source_host_impl.h`
//!   and `.cc`, with its unit test: [`buffered_data_source_host_impl`].
//! - `third_party/blink/renderer/platform/scheduler/common/throttling/type.h` and
//!   `.cc`: [`throttling_type`].
//! - `third_party/blink/renderer/platform/scheduler/main_thread/use_case.h` and
//!   `.cc`: [`use_case`].
//! - `third_party/blink/renderer/platform/scheduler/public/frame_status.h`, and
//!   `GetFrameStatus` from `.../main_thread/frame_status.cc`: [`frame_status`].
//! - `third_party/blink/renderer/platform/text/emoji_segmentation_category.h`:
//!   [`emoji_segmentation_category`].
//! - `third_party/blink/renderer/platform/theme_types.h`: [`theme_types`].
//! - `third_party/blink/renderer/platform/wtf/text/unicode_string.h`:
//!   [`unicode_string`].
//!
//! ## Not ported
//!
//! - `third_party/blink/renderer/platform/heap/thread_local.h`: the macros
//!   `BLINK_HEAP_DECLARE_THREAD_LOCAL_GETTER` and
//!   `BLINK_HEAP_DEFINE_THREAD_LOCAL_GETTER` declare and define a getter. Rust
//!   has `thread_local!` for that, so they are not ported. The Windows, Android
//!   and Apple settings are not ported either.
//! - `third_party/blink/renderer/platform/graphics/dark_mode_lab_color_space.h`:
//!   Skia's `SkM44::invert` is replaced by Gauss-Jordan elimination, see the
//!   module.
//! - `third_party/blink/renderer/platform/wtf/text/unicode_string.h`: ICU's case
//!   folding and comparison are the trait `IcuUnicodeCalls`, which the caller
//!   supplies.
//!
//! ## Tests not ported
//!
//! No test is left out of the files above. The tests of
//! `transform_view_test.cc`, `dark_mode_lab_color_space_test.cc` and
//! `buffered_data_source_host_impl_unittest.cc` are ported in their modules.
//!
//! ## Differences from the C++
//!
//! - `smil_repeat_count`, `dark_mode_lab_color_space` and `dawn_command_serializers`
//!   have `DCHECK`s as `debug_assert!`, which are checked in debug builds only.
//! - `transform_view`: the view keeps one iterator over the range, where the C++
//!   keeps a begin and an end iterator. `end()` is an exhausted iterator of the
//!   same type, made by passing over the remaining elements. `operator==` is
//!   `same_position`, which compares the number of elements left, and is only
//!   available for iterators that know their length, since std iterators have no
//!   `==`. The postfix `operator++` is the same call as `next`.
//! - `web_time_range_exported`: `WebTimeRanges` keeps its list private in the
//!   crate `third-party-blink-s6`, so the list is rebuilt and written back.
//! - `font_fallback_priority`, `frame_status` and `emoji_segmentation_category`
//!   use Rust enums with distinct values. The C++ constants that share a value
//!   (`kSpecialCasesCount` and `kMainFrameVisible`) are constants here.
//! - `frame_status`: `GetFrameStatus` is ported from `frame_status.cc`, which is
//!   not in this slice, because it is short. Its `FrameScheduler` and
//!   `PageScheduler` are traits.
//! - `buffered_data_source_host_impl`: the tick clock is owned by the host, as a
//!   `Box<dyn Clock>`, where the C++ keeps a pointer. The progress callback is a
//!   `Box<dyn FnMut()>`.
//! - `dawn_command_serializers`: the `volatile` of the command buffer is not kept.
//!   `USE_DAWN` is taken as on.
//! - `throttling_type`, `use_case`: `perfetto::StaticString` is
//!   `Option<&'static str>`, with `None` for the null value.

pub mod buffered_data_source_host_impl;
pub mod dark_mode_lab_color_space;
pub mod dawn_command_serializers;
pub mod emoji_segmentation_category;
pub mod font_fallback_priority;
pub mod frame_status;
pub mod heap_thread_local;
pub mod smil_repeat_count;
pub mod theme_types;
pub mod throttling_type;
pub mod transform_view;
pub mod unicode_string;
pub mod use_case;
pub mod web_time_range_exported;
pub mod xr_session_viewport_scaler;
