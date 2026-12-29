// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files in `media/base` (slice `media-base-s4`).
//!
//! ## Files ported
//!
//! - `media/base/video_color_space.h` and `.cc`: `video_color_space`, with the
//!   enums `PrimaryID`, `TransferID` and `MatrixID`, and `VideoColorSpace`.
//! - `media/base/video_types.h` and `.cc`: `video_types`, with
//!   `VideoPixelFormat`, `VideoChromaSampling` and the format functions.
//! - `media/base/ranges.h` and `.cc`: `ranges`, with `Ranges<T>`.
//! - `media/base/picture_in_picture_events_info.h` and `.cc`:
//!   `picture_in_picture_events_info`, with `AutoPipReason`, `AutoPipInfo` and
//!   `PictureInPictureEventsInfo`.
//! - `media/base/media_log_message_levels.h` and `.cc`:
//!   `media_log_message_levels`.
//! - `media/base/media_status.h` and `.cc`: `media_status`, with `MediaStatus`.
//! - `media/base/overlay_info.h` and `.cc`: `overlay_info`, with `OverlayInfo`.
//! - `media/base/media_player_logging_id.h` and `.cc`:
//!   `media_player_logging_id`.
//! - `media/base/media_log_record.h`: `media_log_record`, with `MediaLogRecord`.
//! - `media/base/audio_decoder_config.h` and `.cc`: `audio_decoder_config`,
//!   with `AudioDecoderConfig`.
//! - `media/base/status.h` and `.cc`: `status`, with `TypedStatus<T>`. Most of
//!   it is ported. See "Not ported" below.
//! - `media/base/bitrate.h` and `.cc`: `bitrate`, with `Bitrate`.
//!
//! ## Not ported
//!
//! - `media/base/status.h` and `status.cc`: the logging. `TypedStatus::Log`,
//!   `TypedStatus::DebugLog`, `TypedStatus::LogInternal` and
//!   `StatusData::RenderToLogWriter` write to the log, and they are left out.
//!   The `OkCodeInhibitor` and `An_Ok_Status_May_Not_Be_Used_For_Construction_With_Data`
//!   check that an OK code is not used with data at compile time. Here the
//!   same check is a `debug_assert!` in the constructors that take a code that
//!   is not OK.
//! - The serializers `MediaSerializer<StatusData>`, `MediaSerializer<base::Location>`
//!   and `MediaSerializerDebug<TypedStatus<T>>` are in
//!   `media/base/media_serializers.h`, which is in another slice. Their
//!   behaviour is written again in `status.rs` as `status_data_to_value` and
//!   `location_to_value`, so that the tests can run.
//! - `base::Location` is `std::panic::Location`, and `FROM_HERE` is
//!   `#[track_caller]`.
//! - The `Mojo` friends of `TypedStatus` and the `MediaLog` friend.
//! - Logging in `picture_in_picture_events_info`, `media_log_message_levels`
//!   and `media_status`: there is none in those files.
//!
//! ## Tests not ported
//!
//! - `status_unittest.cc`: all tests are ported, with the same inputs and
//!   expected values. The check for the file name looks for `status_tests.rs`,
//!   where the C++ looks for `status_unittest.cc`.
//! - `video_color_space_unittest.cc`, `video_types_unittest.cc`,
//!   `ranges_unittest.cc`, `bitrate_unittest.cc` and
//!   `audio_decoder_config_unittest.cc`: all tests are ported. The
//!   parameterized `VideoColorSpaceRoundTripTest` cases are a loop over one table
//!   of cases, with the same names in the assertion messages.
//! - `picture_in_picture_events_info`, `media_log_message_levels`,
//!   `media_status`, `overlay_info`, `media_player_logging_id` and
//!   `media_log_record` have no C++ unit tests. The tests in those modules, if
//!   any, are new.
//!
//! ## Differences from the C++
//!
//! - Enums that the C++ holds as `int` are Rust enums with the valid values.
//!   `VideoPixelFormat::from_i32` and `is_valid_video_pixel_format_value` take
//!   the number, and return `None` or false for deprecated and unknown numbers.
//! - `VideoPixelFormatToString`, `VideoChromaSamplingToString` and the other
//!   name functions return `&'static str`, not `std::string`.
//! - `Ranges::start`, `end` and `back` return `Option`, since the C++ indexes the
//!   list without a check. `Ranges::contains` returns false past the end.
//!   `Ranges::add` has its `DCHECK_LT` as a `debug_assert!`, and the `TimeDelta`
//!   specialization is the same check.
//! - `VideoColorSpace` has the constructor from `int` values as
//!   `VideoColorSpace::from_ints`, since Rust has no overloads.
//!   `VideoColorSpace::to_string_form` is the C++ `ToString`.
//! - `Bitrate`: the `int` and `uint64_t` overloads are deleted in C++, and
//!   here the arguments are `u32`. `Bitrate::to_string_form` prints the values
//!   as signed `i32`, as the C++ `%d` does.
//! - `MediaLogRecord::Type` is `MediaLogRecordType`, and the field `type` is
//!   `record_type`.
//! - `AudioDecoderConfig`: the default is the uninitialized object. The
//!   `bytes_per_frame` product wraps on overflow, where C++ is undefined.
//! - Callbacks: `RepeatingCallback` is `Rc<dyn Fn>` and `OnceCallback` is
//!   `Box<dyn FnOnce>`, as in `chromium-base`.
//! - `TypedStatus<T>` takes a traits type that implements
//!   `TypedStatusTraits` with an associated `Codes` type. Its `Codes` implement
//!   `StatusCodes`. The C++ `OnCreateFrom` is `OnCreateFrom<D>`.
//! - `TypedStatus::code` returns `Option`: `None` for an OK status when the
//!   traits have no OK code, which is undefined in C++.
//! - `TypedStatus::message` of an OK status returns `""` and asserts in debug
//!   builds. The C++ code dereferences a null pointer there.
//! - `TypedStatus` has no `operator==` with a code. Use `equals_code`, or
//!   `code_equals_status`.

pub mod audio_decoder_config;
pub mod bitrate;
pub mod media_log_message_levels;
pub mod media_log_record;
pub mod media_player_logging_id;
pub mod media_status;
pub mod overlay_info;
pub mod picture_in_picture_events_info;
pub mod ranges;
pub mod status;
pub mod video_color_space;
pub mod video_types;
