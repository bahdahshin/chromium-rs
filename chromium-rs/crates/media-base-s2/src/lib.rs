// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files in `media/base` (slice `media-base-s2`).
//!
//! ## Files ported
//!
//! - `media/base/media_switches.h` and `media_switches.cc`: the switch names
//!   in [`switches`], and the features, feature parameters and functions in
//!   [`media_switches`].
//! - `media/base/audio_codecs.h` and `audio_codecs.cc`: [`audio_codecs`].
//! - `media/base/encryption_scheme.h` and `encryption_scheme.cc`:
//!   [`encryption_scheme`].
//! - `media/base/buffering_state.h` and `buffering_state.cc`:
//!   [`buffering_state`].
//! - `media/base/media_serializers_base.h`: [`media_serializers_base`]. There
//!   is no `.cc`.
//! - `media/base/video_transformation.h`: [`video_transformation`]. Its `.cc`
//!   is not in this slice; see below.
//! - `media/base/video_spatial_format.h` and `video_spatial_format.cc`:
//!   [`video_spatial_format`].
//! - `media/base/waiting.h`: [`waiting`].
//!
//! ## Build configuration
//!
//! The C++ chooses code with `BUILDFLAG`s and OS macros. The OS choice is
//! Linux, not ChromeOS. Windows, Apple, Android and Fuchsia branches are not
//! ported. The build flags are the constants `BUILD_*` in [`media_switches`],
//! and they hold the values of a Linux desktop build on x86-64 with
//! PulseAudio. With them, the features have the defaults of that build.
//! Features and switches of the ChromeOS-only code are defined, with the
//! ChromeOS defaults.
//!
//! ## Not ported
//!
//! - The Windows, Apple, Android and Fuchsia code. That is the switches and
//!   features that exist only for those systems, and the functions
//!   `IsAndroidZeroCopyVideoCaptureEnabled`,
//!   `IsMacCatapSystemLoopbackCaptureSupported`,
//!   `IsMacSckSystemLoopbackCaptureSupported`,
//!   `IsMediaFoundationD3D11VideoCaptureEnabled` and
//!   `IsWindowsProcessLoopbackCaptureSupported`. Each is `other-system` in
//!   `PORTED.tsv`.
//! - The Mac and Windows branches of `IsApplicationLoopbackCaptureSupported`,
//!   `IsDedicatedMediaServiceThreadEnabled`, `IsRestrictOwnAudioSupported`,
//!   `IsSystemEchoCancellationEnforced` and the functions that follow it,
//!   `IsSystemLoopbackAsAecReferenceEnabled`, and
//!   `IsMacAVFoundationPlaybackSupported`. Their Linux branches are ported.
//!   The Mac and Windows features they use are not.
//! - Logging. The C++ `LOG(WARNING)` in `GetPassthroughAudioFormats` is not
//!   ported. A failed C++ `CHECK` panics, as in `GetAecAddedDelay`.
//! - The C++ `DCHECK`s, which are not ported. Rust enums cannot hold values
//!   out of range.
//! - The C++ static caches. `GetPassthroughAudioFormats` reads the command
//!   line each time, and `IsDedicatedMediaServiceThreadEnabled` takes the
//!   feature list as an argument. Feature state and the command line are
//!   passed in, not read from process globals.
//! - `BUILDFLAG` conditions are not the flags of every build. The features
//!   are all defined, even when a build flag excludes the C++ declaration.
//! - The `friend` declarations and `MEDIA_EXPORT`, which only set symbol
//!   visibility.
//! - The C++ code of `ParseDolbyAc4CodecId` and `ParseIamfCodecId` is behind
//!   build flags. Here it is always compiled, because the parsers are pure.
//! - The `ostream` operators: `operator<<` is `Display`.
//!
//! ## Tests not ported
//!
//! - None of the C++ tests is left out. `audio_codecs_unittest.cc` and
//!   `video_transformation_unittest.cc` are ported in `audio_codecs_tests.rs`
//!   and `video_transformation_tests.rs`. The other files have no unit tests
//!   in the C++ tree, and `tests.rs` has tests derived from the C++.
//!
//! ## Differences from the C++
//!
//! - `AudioCodec`, `AudioCodecProfile`, `EncryptionScheme`, `BufferingState`,
//!   `BufferingStateChangeReason`, `WaitingReason`, `VideoRotation`,
//!   `VideoStereoMode` and `VideoProjectionType` are Rust enums, with the
//!   C++ values as discriminants where they are histogrammed. The `kMaxValue`
//!   members are constants.
//! - `EncryptionSchemeSet` is a `BTreeSet`, as `base::EnumSet`, in other
//!   crates.
//! - `BufferingStateCb` and `WaitingCb` are `Rc<dyn Fn>`, as other crates
//!   write `RepeatingCallback`.
//! - `SerializableBufferingState<T>` takes a marker type for the C++ template
//!   argument. The default `suspended_start` is set by [`SerializableBufferingState::new`].
//! - Parsing functions return `Option`. The C++ out parameters, which may be
//!   null, are the return values.
//! - `ParseIamfCodecId("iamf")` returns `(0, 0)`. The C++ leaves its out
//!   parameters unset.
//! - `VideoTransformation` has a constructor from an angle, `from_angle`, and
//!   one from a matrix, `from_matrix`. The header's `VideoTransformation(double,
//!   bool)` and `VideoTransformation(span<4>)` constructors are these.
//! - Codec ids are `&str`. A non-UTF-8 id is an unknown codec in C++ too,
//!   because every comparison is with ASCII text.
//! - The string serializer takes `&[u8]`: a C++ string can hold non-UTF-8
//!   bytes, which become "".
//! - `VideoTransformation`'s functions from `video_transformation.cc`: this
//!   slice's file list has only the header, so `video_transformation.cc` is
//!   ported here only so that the header's type and its unit test work. Those
//!   functions are not counted in `PORTED.tsv`.
//! - `FeatureParam<TimeDelta>` is read with [`media_switches::time_delta_param`],
//!   because `chromium-base` has no `ParamValue` for `TimeDelta`.
//! - The C++ `DCHECK` in `ParseDolbyAc4CodecId` that the first part is
//!   "ac-4" is not ported. Ids such as "ac-4x.02.01.00" are rejected, as the
//!   C++ rejects them in a release build.
//!

pub mod audio_codecs;
pub mod buffering_state;
pub mod encryption_scheme;
pub mod media_serializers_base;
pub mod media_switches;
pub mod switches;
pub mod video_spatial_format;
pub mod video_transformation;
pub mod waiting;

#[cfg(test)]
mod audio_codecs_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod video_transformation_tests;
