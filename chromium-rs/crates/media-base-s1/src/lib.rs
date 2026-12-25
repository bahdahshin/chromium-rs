// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files in `media/base` (slice `media-base-s1`).
//!
//! ## Files ported
//!
//! - `media/base/agtm.h`, `agtm.cc`: `matches_agtm_t35`, `set_agtm_from_t35`,
//!   `set_agtm_from_t35_with_country_code`. The Skia parser is a parameter.
//! - `media/base/audio_bus.h`, `audio_bus.cc`: `AudioBus`, `SampleTypeTraits`.
//! - `media/base/audio_glitch_info.h`, `audio_glitch_info.cc`: `AudioGlitchInfo`,
//!   `Accumulator`, `Direction`.
//! - `media/base/audio_latency.h`: `AudioLatencyType`, `AudioLatency`.
//! - `media/base/audio_point.h`, `audio_point.cc`: `Point`, `points_to_string`.
//! - `media/base/audio_parameters.h`, `audio_parameters.cc`: `AudioParameters`,
//!   `HardwareCapabilities`, the buffer parameter structs and the buffer size functions.
//! - `media/base/channel_layout.h`, `channel_layout.cc`: `ChannelLayout`,
//!   `Channels`, `ChannelLayoutConfig` and the channel functions.
//! - `media/base/cdm_config.h`, `cdm_config.cc`: `CdmConfig`.
//! - `media/base/limits.h`: the limits as constants.
//! - `media/base/sample_format.h`, `sample_format.cc`: `SampleFormat` and its functions.
//! - `media/base/timestamp_constants.h`: `NO_TIMESTAMP`, `INFINITE_DURATION`.
//!
//! `audio_latency.cc` is also ported (in `audio_latency.rs`), but it is not in
//! this slice's file list, so it is not counted in `PORTED.tsv`.
//!
//! ## Not ported
//!
//! - The Windows, Apple, Android and Fuchsia branches. The Linux and ChromeOS
//!   branches are ported. The ChromeOS branches are selected by the `chromeos`
//!   feature, and Linux is the default. The Fuchsia usage names are ported,
//!   because `EffectsMaskToString` is not limited to Fuchsia.
//! - Trace events (`AudioGlitchInfo::MaybeAddTraceEvent`).
//! - Logging. A failed C++ `CHECK` panics with a message. `DCHECK` is a
//!   `debug_assert!`, so it is not checked in release builds.
//! - `AudioBus::WrapMemory` with a `uint8_t` span. Viewing float memory as bytes
//!   needs `unsafe`. The bitstream case of `WrapMemory` over float memory is
//!   not ported for the same reason. Bitstream buses are owned, and their data
//!   is a `Vec<u8>`.
//! - The trailing `audio[1]` bytes of `AudioInputBufferParameters` and
//!   `AudioOutputBufferParameters`. The Rust structs have the same fields and
//!   alignment, and the buffer size functions compute the same sizes.
//! - The `Skia` parser. `set_agtm_from_t35` takes the parser as a trait object
//!   from `ui-gfx-s5`.
//! - The `friend` declarations and the template form of
//!   `ChannelLayoutConfig::FromLayout<layout>()`. The runtime
//!   `ChannelLayoutConfig::from_layout(layout)` covers both.
//! - `vector_math` (`FMUL`, `FCLAMP`) and `AudioTimestampHelper::TimeToFrames`
//!   (`media-base-s5`). They are written inline, in `audio_bus.rs` and
//!   `audio_latency.rs`.
//!
//! ## Tests not ported
//!
//! - `AudioBusTest.WrapMemory` and `AudioBusTest.CopyTo`: the cases that wrap a
//!   `uint8_t` span (see above).
//! - `AudioBusTest.Bitstream`: the byte-span wrap case.
//! - `AudioBusTest.TryCreate`: the `ARCH_CPU_32_BITS` block, and the
//!   `INT_MAX` frame case. The second one allocates about 16 GiB.
//!
//! The unit tests are in `#[cfg(test)]` modules next to the code, and in
//! `audio_bus_tests.rs` and `audio_parameters_tests.rs`.
//!
//! ## Differences from the C++
//!
//! - Frame counts and channel indices are `i32`, as in C++. Offsets inside
//!   the buffers are `usize`.
//! - Channel data is one `Vec<f32>`. It is aligned without `unsafe` by choosing
//!   an offset from the address of the `Vec`. `set_channel_data` and
//!   `wrap_memory` take `&mut [f32]`, and the wrapped memory is borrowed for
//!   the lifetime of the bus.
//! - `AudioBus::set_wrapped_data_deleter` takes a `Box<dyn FnOnce()>`. The
//!   deleter runs when the bus is dropped.
//! - Calls that fail in C++ and return `nullptr` return `Option`.
//! - The `AudioBusDeathTest` cases and the `EXPECT_CHECK_DEATH` cases are
//!   `#[should_panic]` tests. Such a test passes when the call panics, for any
//!   reason.
//! - The sample traits of `audio_sample_types.h` are test-only: the integer
//!   and float conversions are written in `audio_bus_tests.rs`.
//! - Sizes that overflow in C++ `CheckedNumeric` return `None` in the checked
//!   functions. The unchecked functions panic.
//! - The UMA histogram names are the same. The histogram is passed in as a
//!   `&Histograms` by the caller. The C++ global is not used.
//! - `AudioOutputBufferParameters` has `AtomicI64` and `AtomicU64` glitch
//!   counters, so the counters can be shared between threads.
//! - `CdmConfig` and the boolean fields print as `0` and `1`, as the C++
//!   stream does.
//! - Sample traits (`audio_sample_types.h`) are not ported in any crate. The
//!   crate defines `SampleTypeTraits`, and the test module implements it for
//!   the four sample types.
//! - `ChannelLayoutConfig` keeps its fields private. Its constructor checks
//!   the channel count, so an invalid pair panics, as the C++ `CHECK` does.

pub mod agtm;
pub mod audio_bus;
pub mod audio_glitch_info;
pub mod audio_latency;
pub mod audio_parameters;
pub mod audio_point;
pub mod cdm_config;
pub mod channel_layout;
pub mod limits;
pub mod sample_format;
pub mod timestamp_constants;
