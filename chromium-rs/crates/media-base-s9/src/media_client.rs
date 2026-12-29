// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_client.{h,cc}`.
//!
//! The types of the decoder and encoder configurations, of the audio
//! parameters and of the external memory (`AudioType`, `VideoType`,
//! `AudioCodec`, `AudioParameters`, `AudioRendererAlgorithmParameters`,
//! `DecoderBuffer::ExternalMemory`) are in files that no crate has yet. They
//! are associated types of the traits here.

use std::marker::PhantomData;

/// `media::ExternalMemoryAllocator`: copies data into memory that the
/// embedder allocates.
pub trait ExternalMemoryAllocator {
    /// `DecoderBuffer::ExternalMemory`.
    type ExternalMemory;

    /// `CopyFrom`. Returns `None` where the C++ `unique_ptr` is null.
    fn copy_from(&mut self, span: &[u8]) -> Option<Box<Self::ExternalMemory>>;
}

/// `media::MediaClient`: a client interface for embedders (for example
/// content/renderer) to provide customized key systems and decoders.
///
/// Its methods take `&mut self`, as the C++ non-const methods do.
pub trait MediaClient {
    /// `media::AudioType`.
    type AudioType;
    /// `media::VideoType`.
    type VideoType;
    /// `media::AudioCodec`.
    type AudioCodec;
    /// `media::AudioParameters`.
    type AudioParameters;
    /// `media::AudioRendererAlgorithmParameters`.
    type AudioRendererAlgorithmParameters;
    /// The `ExternalMemoryAllocator` that the embedder provides.
    type Allocator: ExternalMemoryAllocator;

    /// Returns true if the given audio decoder config is supported.
    fn is_decoder_supported_audio_type(&mut self, type_: &Self::AudioType) -> bool;

    /// Returns true if the given video decoder config is supported.
    fn is_decoder_supported_video_type(&mut self, type_: &Self::VideoType) -> bool;

    /// Returns true if the given video encoder config is supported.
    fn is_encoder_supported_video_type(&mut self, type_: &Self::VideoType) -> bool;

    /// Returns true if the compressed audio `codec` format is supported by the
    /// audio sink.
    fn is_supported_bitstream_audio_codec(&mut self, codec: Self::AudioCodec) -> bool;

    /// Returns true if audio tracks should be suppressed (neither decoded nor
    /// rendered).
    fn should_suppress_audio_tracks(&mut self) -> bool;

    /// Optionally returns audio renderer algorithm parameters.
    fn get_audio_renderer_algorithm_parameters(
        &mut self,
        audio_parameters: Self::AudioParameters,
    ) -> Option<Self::AudioRendererAlgorithmParameters>;

    /// Returns the custom allocator if the embedder has provided one, else
    /// `None`. When an allocator is provided, the MSE pipeline uses it during
    /// StreamParserBuffer creation. The SRC playback pipeline does not
    /// currently use the allocator, but could be updated to do so.
    fn get_media_allocator(&mut self) -> Option<&mut Self::Allocator>;
}

/// The process-wide `MediaClient` slot of `SetMediaClient` and
/// `GetMediaClient`. The C++ global is a raw pointer that the embedder owns.
/// Here the embedder owns the slot, and passes it to the code that needs the
/// client, so that tests can each have their own.
///
/// If a customized client is needed, it should be set early, before the
/// client could possibly be used.
pub struct MediaClientSlot<'a, C: MediaClient + ?Sized> {
    media_client: Option<&'a mut C>,
    // `C` is only used through the reference, so the marker keeps the
    // variance of the C++ pointer.
    _client: PhantomData<fn(&mut C)>,
}

impl<'a, C: MediaClient + ?Sized> MediaClientSlot<'a, C> {
    /// A slot with no client, as the C++ global is `nullptr` at first.
    pub fn new() -> Self {
        MediaClientSlot {
            media_client: None,
            _client: PhantomData,
        }
    }

    /// `SetMediaClient`: sets the client. `None` clears it, as `nullptr` does.
    pub fn set_media_client(&mut self, media_client: Option<&'a mut C>) {
        self.media_client = media_client;
    }

    /// `GetMediaClient`: returns the client, or `None` if no customized client
    /// is needed.
    ///
    /// The C++ function is only for media itself: `IS_MEDIA_IMPL` or
    /// `MEDIA_BLINK_IMPLEMENTATION`. This port has no such condition.
    pub fn get_media_client(&mut self) -> Option<&mut C> {
        self.media_client.as_deref_mut()
    }
}

impl<'a, C: MediaClient + ?Sized> Default for MediaClientSlot<'a, C> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An allocator that copies into a `Vec<u8>`.
    #[derive(Default)]
    struct CopyingAllocator {
        copies: usize,
    }

    impl ExternalMemoryAllocator for CopyingAllocator {
        type ExternalMemory = Vec<u8>;

        fn copy_from(&mut self, span: &[u8]) -> Option<Box<Vec<u8>>> {
            self.copies += 1;
            Some(Box::new(span.to_vec()))
        }
    }

    /// A client that supports the audio type 1 and the video type 2, and
    /// counts how often it is asked.
    #[derive(Default)]
    struct TestClient {
        allocator: Option<CopyingAllocator>,
        asked: usize,
    }

    impl MediaClient for TestClient {
        type AudioType = u32;
        type VideoType = u32;
        type AudioCodec = u32;
        type AudioParameters = u32;
        type AudioRendererAlgorithmParameters = (u32, u32);
        type Allocator = CopyingAllocator;

        fn is_decoder_supported_audio_type(&mut self, type_: &u32) -> bool {
            self.asked += 1;
            *type_ == 1
        }
        fn is_decoder_supported_video_type(&mut self, type_: &u32) -> bool {
            self.asked += 1;
            *type_ == 2
        }
        fn is_encoder_supported_video_type(&mut self, type_: &u32) -> bool {
            self.asked += 1;
            *type_ == 3
        }
        fn is_supported_bitstream_audio_codec(&mut self, codec: u32) -> bool {
            codec == 4
        }
        fn should_suppress_audio_tracks(&mut self) -> bool {
            true
        }
        fn get_audio_renderer_algorithm_parameters(
            &mut self,
            audio_parameters: u32,
        ) -> Option<(u32, u32)> {
            (audio_parameters != 0).then_some((audio_parameters, 0))
        }
        fn get_media_allocator(&mut self) -> Option<&mut CopyingAllocator> {
            self.allocator.as_mut()
        }
    }

    #[test]
    fn slot_starts_empty_and_returns_the_client_once_set() {
        let mut client = TestClient::default();
        let mut slot = MediaClientSlot::new();
        assert!(slot.get_media_client().is_none());
        slot.set_media_client(Some(&mut client));
        assert!(slot.get_media_client().is_some());
        slot.set_media_client(None);
        assert!(slot.get_media_client().is_none());
    }

    #[test]
    fn slot_default_is_empty() {
        let mut slot: MediaClientSlot<'_, TestClient> = MediaClientSlot::default();
        assert!(slot.get_media_client().is_none());
    }

    #[test]
    fn client_methods_are_called_through_the_slot() {
        let mut client = TestClient::default();
        {
            let mut slot = MediaClientSlot::new();
            slot.set_media_client(Some(&mut client));
            let got = slot.get_media_client().expect("client was set");
            assert!(got.is_decoder_supported_audio_type(&1));
            assert!(!got.is_decoder_supported_video_type(&1));
            assert!(got.is_decoder_supported_video_type(&2));
            assert!(got.is_encoder_supported_video_type(&3));
            assert!(got.is_supported_bitstream_audio_codec(4));
            assert!(got.should_suppress_audio_tracks());
            assert_eq!(Some((5, 0)), got.get_audio_renderer_algorithm_parameters(5));
            assert_eq!(None, got.get_audio_renderer_algorithm_parameters(0));
            assert!(got.get_media_allocator().is_none());
        }
        assert_eq!(4, client.asked);
    }

    #[test]
    fn allocator_copies_the_span() {
        let mut client = TestClient {
            allocator: Some(CopyingAllocator::default()),
            asked: 0,
        };
        let allocator = client.get_media_allocator().expect("allocator is set");
        let copied = allocator.copy_from(&[1, 2, 3]).expect("copy");
        assert_eq!(vec![1, 2, 3], *copied);
        assert_eq!(1, allocator.copies);
    }
}
