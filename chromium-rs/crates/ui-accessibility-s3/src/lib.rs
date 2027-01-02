// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `ui/accessibility/ax_action_target.h`, `ax_attributes.{h,cc}`,
//!   `ax_bitset.h`, `ax_common.h`, `ax_mode_histogram_logger.{h,cc}`,
//!   `null_ax_action_target.{h,cc}`, `platform/inspect/ax_inspect_utils.{h,cc}`
//!   and `platform/inspect/ax_tree_indexer.h`
//! - `ui/accessibility/ax_text_utils.{h,cc}` in [`ax_text_utils`]
//! - `ui/gl/debug_utils.{h,cc}` in [`debug_utils`], `gl_helper.{h,cc}`,
//!   `scoped_egl_image.{h,cc}` and `sync_control_vsync_provider.{h,cc}`
//! - `google_apis/gcm/base/mcs_message.{h,cc}`,
//!   `google_apis/gcm/engine/connection_event_tracker.{h,cc}` and
//!   `google_apis/gcm/engine/heartbeat_manager.{h,cc}` in [`heartbeat_manager`]
//!
//! The function-by-function status is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `ui/accessibility/ax_text_utils.h`: `ActionVerbToLocalizedString` and
//!   `ActionVerbToUnlocalizedString` are declared, but defined in no file of
//!   the source tree. Their strings are not known, so they are not ported.
//! - Logging: `LOG`, `DLOG` and `DVLOG` calls are left out. The failed
//!   `DCHECK`s are `debug_assert!`s.
//!
//! ## Tests not ported
//!
//! - `ui/accessibility/ax_text_utils_unittest.cc`, test
//!   `BlinkWordBoundariesUseUtf16AndDictionaryBreaks`: all rows are ported. The
//!   test breaks stand in for ICU's dictionary with two Thai words and one
//!   rule for Han text. The locale loop (`en-US`, `th-TH`) is not ported: the
//!   test breaks do not depend on the locale, so the loop would run the same
//!   rows twice.
//!
//! Every other TEST of the slice's unit tests is ported, with the same inputs
//! and expected values: 14 in `ax_text_utils` and 9 in `heartbeat_manager`.
//!
//! ## Differences from the C++
//!
//! - `ax_common`: `AX_FAIL_FAST_BUILD` is `cfg!(debug_assertions)`. The
//!   `SANITIZER_CHECK*` macros are `assert!` in that case and `debug_assert!`
//!   otherwise.
//! - `ax_attributes`: the traits are the `AttributeTraits` trait with a generic
//!   associated type for the return type. Strings are `String`, and attributes
//!   are kept in key order, as `base::flat_map` keeps them.
//! - `ax_bitset`: the enum is converted with the `BitsetEnum` trait. `1u << i`
//!   with an index of 32 or more panics in debug builds.
//! - `ax_action_target`: `AXActionData` is not ported in any crate, so the
//!   trait is generic over the action type `A`. `SetSelection` takes
//!   `Option<&dyn AXActionTarget<A>>` for the two targets.
//! - `ax_mode_histogram_logger`: the histogram sink is a parameter of type
//!   `chromium_base::metrics::Histograms`, where C++ writes to the global UMA.
//! - `ax_inspect_utils`: `AXMakeOrderedKey` takes an `i32` position. The cut
//!   in `AXFormatValue` uses `str::get`, and yields an empty name if the cut is
//!   not on a character boundary. A key from `ax_make_ordered_key` always has
//!   ASCII digits there.
//! - `ax_tree_indexer`: the nodes are in a `BTreeMap`, and `node_by` returns
//!   `Option`. The first identifier of a node is kept, as `std::map::insert`
//!   keeps it.
//! - `ax_text_utils`: ICU is the [`ax_text_utils::TextBreaks`] trait, with word
//!   segments, grapheme and sentence boundaries and the character classes. The
//!   logic around it is ported. The break iterator is opened per call, as
//!   `base::i18n::BreakIterator` is. `base::checked_cast<int>` panics where it
//!   does not fit. `FindAccessibleTextBoundary` panics where the C++ `CHECK`s or
//!   `NOTREACHED`s fail. Its `# Panics` section says which.
//! - `debug_utils`: `SetPrivateData` is the [`debug_utils::PrivateData`] trait.
//!   The debug-name GUID is a Windows SDK constant that is not in the tree, so
//!   the implementation supplies it. Names are C strings, given as bytes up to
//!   the first NUL.
//! - `gl_helper`: the GL calls go through the `GlHelperCalls` trait, which
//!   extends `ui_gl_s3::scoped_binders::GlBindingCalls`. The GL enum values
//!   were compared with the table of names and values in
//!   `ui/gl/gl_enums_implementation_autogen.h`. `GL_FALSE` and `GL_TRUE` are not
//!   in that table: they are 0 and 1. The log of a failed shader or program is
//!   decoded lossily, and only for the `DCHECK` message.
//! - `scoped_egl_image`: the EGL calls go through `EglImageCalls`, with one
//!   display per caller. An `EGLImageKHR` is a `usize`, with 0 as
//!   `EGL_NO_IMAGE_KHR`.
//! - `sync_control_vsync_provider`: `CLOCK_REALTIME` and `TimeTicks::Now()` are
//!   the `Clock` the caller gives. The driver's values are combined with
//!   saturating or wrapping arithmetic, so that bad values give a result and
//!   do not panic. `invalid_msc_` is not kept, because the C++ only writes it.
//!   `is_hw_clock` is part of `SyncControlSource`, since the C++ class leaves it
//!   pure virtual.
//! - `mcs_message`: the stand-in `MessageLite` types have no wire encoding, so
//!   `ByteSizeLong`, `SerializeAsString` and the copy of a message are the
//!   `McsWire` trait. `GetProtobuf`, `CloneProtobuf` and `SerializeAsString`
//!   return `None` for a message that is not valid.
//! - `connection_event_tracker`: `base::Time::Now()` is the `Clock` given to
//!   `ConnectionEventTracker::new`. `ClientEvent` has the fields that the
//!   tracker sets, with the numbers of `mcs.proto`. The `client_event` field of
//!   the login request is the `ClientEventSink` trait. The connection type and
//!   the `net::Error` codes come from `net-base-s2` and `net-base-s5`.
//! - `heartbeat_manager`: the `RetainingOneShotTimer` is a delayed task of
//!   `chromium_base::task::TaskQueue`, which is kept while it is pending. The
//!   manager is `HeartbeatManager::new(io, power_wrapped, clock, power_monitor)`:
//!   the clock and the power monitor are parameters, where C++ uses the
//!   globals. The clock gives `base::Time` and `base::TimeTicks`. The
//!   `WeakPtr`s of the C++ are an epoch counter that the posted tasks compare.
//!   `HeartbeatConfig` holds the fields of `mcs_proto::HeartbeatConfig`. The
//!   callbacks run with no borrow of the state held. Removing the suspend
//!   observer happens in `Drop`, as the C++ destructor does. The polling for a
//!   missed heartbeat, which the C++ compiles for Linux only, is switched on by
//!   the `poll_for_missed_heartbeat` argument of `HeartbeatManager::new`: Linux
//!   passes `true`, and ChromeOS and the other systems pass `false`. The
//!   suspend observer is used on every system.

pub mod ax_action_target;
pub mod ax_attributes;
pub mod ax_bitset;
pub mod ax_common;
pub mod ax_inspect_utils;
pub mod ax_mode_histogram_logger;
pub mod ax_text_utils;
pub mod ax_tree_indexer;
pub mod connection_event_tracker;
pub mod debug_utils;
pub mod gl_helper;
pub mod heartbeat_manager;
pub mod mcs_message;
pub mod null_ax_action_target;
pub mod scoped_egl_image;
pub mod sync_control_vsync_provider;
