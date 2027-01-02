// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The sample types that `AudioBus` converts interleaved data with.
//!
//! `media-base-s1` defines `AudioBus`'s `SampleTypeTraits`, and
//! `media-base-s12` ports the conversions of `audio_sample_types.h` under its
//! own trait. These wrappers are local types, so they can implement the
//! `AudioBus` trait by calling the conversions of `media-base-s12`.

use media_base_s1::audio_bus::SampleTypeTraits as BusSampleTypeTraits;
use media_base_s12::audio_sample_types::{
    FixedSampleTypeTraits, FloatSampleTypeTraits, SampleTypeTraits as ConversionTraits,
};

/// `Float32SampleTypeTraits`: float samples, clipped to [-1, 1] on the way in.
pub struct Float32;

impl BusSampleTypeTraits for Float32 {
    type ValueType = f32;

    fn to_float(value: f32) -> f32 {
        <FloatSampleTypeTraits<f32> as ConversionTraits>::to_float(value)
    }

    fn from_float(value: f32) -> f32 {
        <FloatSampleTypeTraits<f32> as ConversionTraits>::from_float(value)
    }
}

/// `UnsignedInt8SampleTypeTraits`: unsigned 8-bit samples with a bias of 128.
pub struct UnsignedInt8;

impl BusSampleTypeTraits for UnsignedInt8 {
    type ValueType = u8;

    fn to_float(value: u8) -> f32 {
        <FixedSampleTypeTraits<u8> as ConversionTraits>::to_float(value)
    }

    fn from_float(value: f32) -> u8 {
        <FixedSampleTypeTraits<u8> as ConversionTraits>::from_float(value)
    }
}

/// `SignedInt16SampleTypeTraits`.
pub struct SignedInt16;

impl BusSampleTypeTraits for SignedInt16 {
    type ValueType = i16;

    fn to_float(value: i16) -> f32 {
        <FixedSampleTypeTraits<i16> as ConversionTraits>::to_float(value)
    }

    fn from_float(value: f32) -> i16 {
        <FixedSampleTypeTraits<i16> as ConversionTraits>::from_float(value)
    }
}

/// `SignedInt32SampleTypeTraits`.
pub struct SignedInt32;

impl BusSampleTypeTraits for SignedInt32 {
    type ValueType = i32;

    fn to_float(value: i32) -> f32 {
        <FixedSampleTypeTraits<i32> as ConversionTraits>::to_float(value)
    }

    fn from_float(value: f32) -> i32 {
        <FixedSampleTypeTraits<i32> as ConversionTraits>::from_float(value)
    }
}
