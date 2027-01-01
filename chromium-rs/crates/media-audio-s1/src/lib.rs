// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/audio/alsa` and
//! `media/audio/system_glitch_reporter`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/audio/alsa/alsa_wrapper.h` and `alsa_wrapper.cc`: the [`alsa_wrapper`]
//!   module. `AlsaWrapper` is a trait with one method for each libasound call.
//! - `media/audio/alsa/alsa_util.h` and `alsa_util.cc`: the [`alsa_util`] module.
//! - `media/audio/system_glitch_reporter.h` and `.cc`: the
//!   [`system_glitch_reporter`] module.
//!
//! ## Not ported
//!
//! - The bodies of the `AlsaWrapper` methods in `alsa_wrapper.cc`. Each one only
//!   calls a `snd_*` function of libasound. This crate has no libasound binding
//!   and uses no unsafe code, so the caller implements the trait. The trait
//!   method has the name of the C++ method in snake case.
//! - `media/audio/alsa/alsa_wrapper.h`: the `MEDIA_EXPORT` macro, which only
//!   sets symbol visibility.
//! - `media/audio/system_glitch_reporter.cc`: the `TRACE_EVENT_INSTANT` call in
//!   `UpdateStats`. Tracing is left out of the port.
//! - Logging (`LOG(ERROR)` and `LOG(WARNING)`) is left out, as in the rest of the
//!   port. Where the C++ message calls `StrError`, the port still makes that call.
//! - ALSA constants and enum values. The ALSA headers are not in the source tree,
//!   so the ALSA types are opaque, and the values of `snd_pcm_format_t`,
//!   `snd_pcm_access_t`, `snd_pcm_stream_t` and the open mode are not assigned
//!   here. The port has its own enums for the values that `alsa_util` uses. The
//!   implementation of [`alsa_wrapper::AlsaWrapper`] maps them. The struct
//!   `pollfd` and the callback type `snd_mixer_elem_callback_t` are written from
//!   their Linux definitions and were not compared with a header.
//! - `EINVAL` has the value 22 on Linux. That is the Linux value in the `libc`
//!   crate, version 0.2.170. The errno headers are not in the source tree, so
//!   the value was not compared with a header.
//!
//! ## Tests not ported
//!
//! - `media/audio/alsa/alsa_util_unittest.cc`: `AlsaUtilTest.FreeHwParams` is
//!   ported as `alsa_util::tests::free_hw_params`, with the same calls in the
//!   same order.
//! - `media/audio/alsa/alsa_output_unittest.cc` tests `AlsaPcmOutputStream` in
//!   `media/audio/alsa/alsa_output.cc`, which is in no slice of this crate.
//! - The C++ has no unit tests for `alsa_wrapper.cc` or
//!   `system_glitch_reporter.cc`. The tests in those modules are new. Their
//!   expected values come from reading the C++.
//!
//! ## Differences from the C++
//!
//! - The ALSA calls take raw pointers, as in C. A pointer is only compared with
//!   null or passed back to the implementation. Out parameters are `&mut`. The
//!   device names, mixer names and hint ids are `&[u8]`, because they are C
//!   strings of unknown encoding.
//! - `AlsaWrapper::device_name_get_hint` returns an owned copy, or `None` where
//!   the C function returns `NULL`. `AlsaWrapper::mixer_selem_name` returns
//!   `None` in the same case. The C++ class makes these copies and empty views.
//! - `AlsaWrapper::mixer_poll_descriptors` takes a slice, whose length is the
//!   C `space`.
//! - `ConfigureSwParams` returns `-EINVAL` when the period size is 0, before it
//!   calls any other ALSA function after the software parameters are read.
//! - `SystemGlitchReporter::new` takes the [`chromium_base::metrics::Histograms`]
//!   that the histograms are recorded to. The global UMA functions are not used.
//! - Histogram samples that the C++ passes as `int` are truncated to 32 bits in
//!   the same way. The 64-bit millisecond count of a glitch is cut to `i32`.
//! - The glitch counters wrap on overflow. Glitch durations add with
//!   saturation, as `chromium_base::time::TimeDelta` does.
//! - Integer conversions between `int` and `unsigned int` in the C++ are kept:
//!   negative channel counts and rates become large unsigned values, as in C.

#[cfg(test)]
mod fake_alsa;

pub mod alsa_util;
pub mod alsa_wrapper;
pub mod system_glitch_reporter;
