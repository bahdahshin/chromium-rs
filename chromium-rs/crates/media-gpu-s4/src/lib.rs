// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `media/gpu/h264_builder.{h,cc}`
//! - `media/gpu/h265_builder.{h,cc}`
//! - `media/gpu/h265_dpb.{h,cc}`
//! - `media/gpu/svc_layers.{h,cc}`
//! - `media/gpu/video_encode_accelerator_factory.{h,cc}`
//! - `media/gpu/vp9_picture.{h,cc}`
//! - `media/gpu/vp9_reference_frame_vector.{h,cc}`
//! - `chromeos/ash/components/tether/tether_component.{h,cc}`
//! - `chromeos/ash/components/tether/top_level_host_scan_cache.{h,cc}`
//! - `chromeos/ash/components/trash_service/trash_service_impl.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `BuildPackedH264SPS` in `h264_builder`. The SPS type of `h264-parser`
//!   does not keep the VUI timing and HRD fields, so they cannot be written.
//! - The `AsV4L2...`, `AsVaapi...` and `AsD3D11...` accessors of `H265Picture`
//!   and `VP9Picture`. They return subclasses that live in other slices, and
//!   this crate has no subclass to return, so no accessor is written.
//! - `TrashServiceImpl`, its Mojo receiver set, and `ParseTrashInfoFile`. The
//!   last one needs the deletion date, and the date parser,
//!   `base::Time::FromUTCString`, is NSPR's `PR_ParseTimeString`, which no
//!   crate has. `ValidateAndCreateRestorePath` is ported.
//! - The logging of the C++ (`DVLOG`, `LOG(ERROR)`, `PA_LOG`).
//!
//! ## Tests not ported
//!
//! - `H264BuilderTest.H264BuildParseIdentity` and
//!   `H264BuilderTest.H264BuildParseIdentityWithVUI`. Both round-trip an SPS
//!   through `BuildPackedH264SPS`, which is not ported (see above).
//!
//! ## Tests of another crate
//!
//! `tests/h265_parser_tests.rs` has the nine tests of
//! `media/parsers/h265_parser_unittest.cc` that need the writers of
//! `h265_builder`. The parser itself is in `media-parsers-s2`.
//!
//! ## Differences from the C++
//!
//! - Shared objects are `Rc`, and the state that changes while shared is in
//!   `Cell` or `RefCell`. Callbacks run with no borrow held.
//! - `SupportedProfilesCache` uses a `Mutex`. A poisoned lock is read anyway,
//!   as the C++ `base::Lock` has no poisoning.
//! - The C++ base classes of the tether component and of the host scan
//!   cache are traits with provided methods. `TetherComponent` keeps its
//!   status and observers in `TetherComponentState`.
//! - `TopLevelHostScanCache` takes the active host, the network cache and
//!   the persistent cache as `Rc` handles to traits (`ActiveHostView`,
//!   `HostScanCache`, `PersistentHostScanCache`). The `PersistentHostScanCache`
//!   trait names only the method that this class calls, because that class
//!   is in `chromeos-ash-s10`, which is not ported yet. Timers come from
//!   `TimerFactory`, and each timer is a `OneShotTimer`.
//! - `TopLevelHostScanCache` restores the persisted entries in the order of
//!   their GUIDs. The C++ uses the order of an unordered_map, which is
//!   unspecified.
//! - In the tests of `TopLevelHostScanCache`, the device ID of an active host
//!   is its GUID. This is what the C++ `DeviceIdTetherNetworkGuidMap` returns.
//! - `SVCLayers` starts with zeros for the reference frame numbers.
//! - `ValidateAndCreateRestorePath` returns `None` where the C++ returns an
//!   empty path.
//! - `CHECK` is `assert!` and `DCHECK` is `debug_assert!`. The functions that
//!   can panic say so in their `# Panics` sections.
//! - The `SVCLayers` tests are written as ordinary `#[test]` functions. Their
//!   parameters are the values of the C++ `INSTANTIATE_TEST_SUITE_P` lists.

pub mod h264_builder;
pub mod h265_builder;
pub mod h265_dpb;
pub mod svc_layers;
pub mod tether_component;
pub mod top_level_host_scan_cache;
pub mod trash_service_impl;
pub mod video_encode_accelerator_factory;
pub mod vp9_picture;
pub mod vp9_reference_frame_vector;
