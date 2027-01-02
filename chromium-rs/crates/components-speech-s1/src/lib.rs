// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium's `components/` tree:
//!
//! - `components/speech/audio_buffer.{h,cc}`: [`audio_buffer`].
//! - `components/speech/endpointer/energy_endpointer_params.{h,cc}`:
//!   [`energy_endpointer_params`].
//! - `components/speech/endpointer/energy_endpointer.{h,cc}`:
//!   [`energy_endpointer`].
//! - `components/speech/speech_recognizer_fsm.{h,cc}`:
//!   [`speech_recognizer_fsm`].
//! - `components/profile_metrics/state.{h,cc}`: [`profile_metrics_state`].
//! - `components/on_device_ai/ai_utils.{h,cc}`: [`ai_utils`].
//! - `components/one_time_tokens/core/browser/one_time_token_retrieval_error.{h,cc}`:
//!   [`one_time_token_retrieval_error`].
//! - `components/input/timeout_monitor.{h,cc}`: [`timeout_monitor`].
//! - `components/touch_to_search/core/browser/resolved_search_term.{h,cc}`:
//!   [`resolved_search_term`].
//! - `components/certificate_matching/certificate_principal_pattern.{h,cc}`:
//!   [`certificate_principal_pattern`].
//! - `components/page_info/core/features.{h,cc}`: [`page_info_features`].
//!
//! Each module has the same name as its C++ file pair, except where the folder
//! gives a clearer name.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `LOG`, `DVLOG`, `DCHECK` and trace calls, except as described under
//!   "Differences from the C++". `CHECK` is an `assert!` with a `# Panics`
//!   section.
//! - The Blink types of `third_party/blink/public/mojom/ai`, which no crate has
//!   yet. [`ai_utils`] takes the client and responder types as generic
//!   parameters, and has its own [`ai_utils::ModelStreamingResponseStatus`]
//!   with the values that the conversion returns.
//! - `base::i18n::LanguageTag`, which no crate has. [`page_info_features`] has
//!   its own [`page_info_features::LanguageTag`] with the tag text.
//! - The UMA histograms of `profile_metrics`. They are recorded on a
//!   [`chromium_base::metrics::Histograms`] that the caller passes in. That
//!   recorder keeps only the name and the sample, so the histogram kind of the
//!   C++ (enumeration, boolean or counts up to 1000) is not recorded.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` of `audio_buffer_unittest.cc` and of
//! `certificate_principal_pattern_unittest.cc` is ported, with the same inputs
//! and expected values. The other files have no unit tests in the source tree,
//! and their modules have tests written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - [`audio_buffer::AudioChunk`] keeps its data as bytes, in native byte
//!   order, and not in an aligned array of 16-bit samples. The 16-bit
//!   accessors read and write those bytes. `samples_data16_as_span` returns a
//!   copy, not a view, and `samples_data16_as_writeable_span` returns
//!   [`audio_buffer::Samples16Mut`], which can read and write single samples.
//! - `AudioChunk::AsStringView` and `AsString` return bytes (`&[u8]`, `Vec<u8>`),
//!   since the data is not required to be UTF-8.
//! - `AudioBuffer::DequeueSingleChunk` returns `None` when the buffer is empty.
//!   `AudioChunk::GetSample16` returns `None` for an index out of range.
//! - [`audio_buffer::AudioChunk::from_span`] does not check the value of
//!   `bytes_per_sample`, as the C++ span constructor does not.
//! - In [`energy_endpointer`], the `RMS` function computes the square root of
//!   the mean square minus the square of the mean, as in C++. This is the
//!   standard deviation of the samples. `Status` returns the time as part of a
//!   tuple. Time and length arithmetic that overflows wraps, and a float
//!   converted to an integer saturates. A ring of negative size is empty.
//!   The `default` branch of the C++ state switch handles `POST_SPEECH`, which
//!   changes nothing. The Rust match names that state, and the warning that the
//!   C++ logs there is not ported.
//! - [`speech_recognizer_fsm::SpeechRecognizerFsm`] is a trait. Its state and
//!   dispatch flag are in [`speech_recognizer_fsm::FsmBase`]. The transition
//!   table is the provided method `execute_transition_and_get_next_state`, and
//!   the handlers are required methods.
//! - [`ai_utils::get_enabled_languages_for_feature`] does not compute the
//!   languages of the parameter that are not in the defaults. The C++ uses
//!   that list only for a log message. The returned set is the same as in C++.
//! - [`timeout_monitor::TimeoutMonitor`] runs its tasks on a
//!   [`chromium_base::task::TaskQueue`], which is single threaded. The C++
//!   `base::OneShotTimer` becomes a posted task that is cancelled to stop it.
//! - [`resolved_search_term::ResolvedSearchTerm`] has public fields, not
//!   `const` members. The constructor with all fields is
//!   `ResolvedSearchTerm::new_with_fields`.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod ai_utils;
pub mod audio_buffer;
pub mod certificate_principal_pattern;
pub mod energy_endpointer;
pub mod energy_endpointer_params;
pub mod one_time_token_retrieval_error;
pub mod page_info_features;
pub mod profile_metrics_state;
pub mod resolved_search_term;
pub mod speech_recognizer_fsm;
pub mod timeout_monitor;
