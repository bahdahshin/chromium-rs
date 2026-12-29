// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/speech/soda/soda_async_impl.h`.
//!
//! The header has no `.cc`. It declares the types of the SODA library's C
//! interface and the four `extern "C"` functions, which the SODA library
//! implements. The types become plain Rust structs. The functions become the
//! [`SodaAsyncLibrary`] trait, which the caller supplies.
//!
//! The C structs hold raw pointers and `void*` handles. Here a callback is a
//! boxed closure, so it carries its own state, and the `callback_handle`
//! fields are not needed. The strings and buffers are owned, and their sizes
//! are the lengths of the Rust values, so the `int` size fields are not needed
//! either.

/// `RecognitionResultHandler`: the transcribed text and whether the result is
/// final. The text comes from the SODA library as a C string, which need not
/// be UTF-8, so it is passed on as bytes.
pub type RecognitionResultHandler = Box<dyn FnMut(&[u8], bool)>;

/// `SerializedSodaEventHandler`: one serialized `SodaResponse` proto.
pub type SerializedSodaEventHandler = Box<dyn FnMut(&[u8])>;

/// `SodaConfig`.
pub struct SodaConfig {
    /// The channel count of the audio stream. SODA does not support changing
    /// it mid-stream, so a new SODA instance is needed when it changes.
    pub channel_count: i32,
    /// The sample rate of the audio stream. Same restriction as
    /// `channel_count`.
    pub sample_rate: i32,
    /// The fully-qualified path to the language pack.
    pub language_pack_directory: String,
    /// Called on a recognition event.
    pub callback: RecognitionResultHandler,
    /// The API key used to verify that the binary is called by Chrome.
    pub api_key: String,
}

/// `SerializedSodaConfig`.
pub struct SerializedSodaConfig {
    /// An `ExtendedSodaConfigMsg` serialized as bytes.
    pub soda_config: Vec<u8>,
    /// Called on a SODA event.
    pub callback: SerializedSodaEventHandler,
}

/// `RecognitionContext`: a `RecognitionContext` proto serialized as bytes.
pub struct RecognitionContext {
    pub recognition_context: Vec<u8>,
}

/// The functions of the SODA library that `soda_async_impl.h` declares.
pub trait SodaAsyncLibrary {
    /// The `void*` that `CreateSoda` returns.
    type Handle;

    /// `CreateSoda`. Creates a SODA instance for `config`.
    fn create_soda(&mut self, config: SerializedSodaConfig) -> Self::Handle;

    /// `DeleteSodaAsync`. Deletes the instance `handle` refers to.
    fn delete_soda_async(&mut self, handle: Self::Handle);

    /// `AddAudio`. Adds the audio bytes to the instance `handle` refers to.
    fn add_audio(&mut self, handle: &Self::Handle, audio_buffer: &[u8]);

    /// `UpdateRecognitionContext`.
    fn update_recognition_context(&mut self, handle: &Self::Handle, context: RecognitionContext);
}
