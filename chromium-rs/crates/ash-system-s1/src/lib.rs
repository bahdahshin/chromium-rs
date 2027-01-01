// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's ash/system, media capture and Blink
//! WTF code that this crate covers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ash/system/video_conference/video_conference_common.cc` and
//!   `ash/system/tray/tray_constants.cc`: the defaulted copy, move and
//!   comparison operators are the derives of the Rust types.
//! - `ash/system/tray/tray_constants.cc`: the `static_assert` is a test.
//! - `third_party/blink/renderer/platform/wtf/casting.h`: the
//!   `DowncastTraitsHelper` specialization that accepts a `Derived` which is
//!   a base of `Base` is not ported. A Rust implementation of
//!   [`casting::DowncastTraits`] does that check itself.
//! - `media/capture/video/chromeos/camera_metadata_utils.h` and `.cc`,
//!   `media/capture/video/chromeos/vendor_tag_ops_delegate.cc`, and the
//!   `LOG` and `DVLOG` messages of all files: log output is not ported.
//! - `ash/system/phonehub/phone_hub_metrics.cc`: the `DCHECK`s for the invalid
//!   screens and media types are `debug_assert!`s.
//!
//! ## Tests not ported
//!
//! None. All tests of `media/capture/video_capture_types_unittest.cc`
//! (`VideoCaptureTypesTest.SuggestsConstraints` and
//! `VideoCaptureTypesTest.VideoCaptureParams`) and of
//! `third_party/blink/renderer/platform/wtf/casting_test.cc`
//! (`CastingTest.Basic`) are ported. In `CastingTest.Basic`, the pointer to
//! the `Intermediate` base is a `&dyn Intermediate` view of the same object.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded in a per-thread recorder, returned by
//!   `phone_hub_metrics::histograms`, instead of the global UMA system.
//! - `camera_metadata_utils`: `GetMetadataEntryAsSpan` returns a copy of the
//!   values, not a view of the data. A byte that is not a valid `bool` or
//!   enum value makes the whole result empty.
//! - `camera_metadata_utils`: the entries are sorted with a stable sort. The
//!   C++ uses `std::sort`, which does not keep the order of equal tags.
//! - `camera_metadata_utils`: a null metadata pointer in a function that
//!   changes the metadata changes nothing.
//! - `vendor_tag_ops_delegate`: `GetInfoByName` and `GetInfoByTag` return a
//!   copy of the info, and no entry while the initialization has not
//!   finished. The C++ waits for the IPC thread in that case. The class runs
//!   on one thread.
//! - `vendor_tag_ops_delegate`: `VendorTagInfo::tag` and `r#type` are `None`
//!   where the number is not a value of the generated enum. The C++ stores
//!   the number as a value of the enum.
//! - `vendor_tag_ops_delegate`: the thread check of the DCHECKs is not
//!   ported.
//! - `casting`: `DowncastTraits` is implemented per base type, with the
//!   `cast_ref` and `cast_mut` methods that replace the `static_cast`. Rust
//!   has no `is_base_of`, so the `static_assert`s of the C++ are not checked.
//!   `unsafe_to` panics instead of performing an unchecked cast when the
//!   check is on and the cast fails.
//! - `video_capture_types`: the `kMaxValue` entries of the enums are the
//!   associated constants `MAX_VALUE`.
//! - `video_conference_common`: an empty `base::UnguessableToken` is `None` in
//!   `TitleChangeInfo::id` and `VideoConferenceMediaAppInfo::id`, because the
//!   Rust token is never zero.
//! - `camera_metadata_utils`: `Rational` and the other value types are
//!   converted to and from bytes by the [`camera_metadata_utils::MetadataValue`]
//!   trait, in place of the `entry_type_of` templates and `memcpy`.
//! - `tray_constants`: the `gfx::Size` and `gfx::Insets` constants are
//!   functions, and the `base::Seconds` constants are `TimeDelta::from_secs`.

pub mod camera_metadata_utils;
pub mod casting;
pub mod input_device_settings_pref_names;
pub mod phone_hub_metrics;
pub mod tray_constants;
pub mod vendor_tag_ops_delegate;
pub mod video_capture_types;
pub mod video_conference_common;
