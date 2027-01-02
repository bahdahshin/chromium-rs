// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sends the transcriptions and state changes of dictation streams to the
//! stream provider of each stream.
//!
//! Port of `chrome/browser/dictation/dictation_multiplexer.{h,cc}`.
//!
//! The multiplexer does not own the providers: it holds `&mut` references for
//! its lifetime `'a`, as the C++ holds raw pointers that it does not own.
//! `base::IdType32<StreamIdTag>` is [`StreamId`]: its generator starts at 1,
//! and 0 is the invalid id.

use std::collections::BTreeMap;

use chrome_browser_s15::dictation_stream_provider::{
    StreamErrorReason, StreamProvider, StreamState,
};

/// `DictationMultiplexer::StreamId`: `base::IdType32<StreamIdTag>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct StreamId(i32);

impl StreamId {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: i32) -> Self {
        Self(value)
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> i32 {
        self.0
    }
}

/// `DictationMultiplexer::StreamId::Generator`: `GenerateNextId` gives 1, 2, ...
#[derive(Debug)]
pub struct StreamIdGenerator {
    next_id: i32,
}

impl Default for StreamIdGenerator {
    fn default() -> Self {
        // kFirstGeneratedId = kInvalidValue + 1.
        Self { next_id: 1 }
    }
}

impl StreamIdGenerator {
    /// `GenerateNextId`.
    pub fn generate_next_id(&mut self) -> StreamId {
        let id = StreamId::from_unsafe_value(self.next_id);
        self.next_id += 1;
        id
    }
}

/// `DictationMultiplexer`.
pub struct DictationMultiplexer<'a, Target: ?Sized> {
    generator: StreamIdGenerator,
    stream_providers: BTreeMap<StreamId, &'a mut dyn StreamProvider<Target = Target>>,
}

impl<'a, Target: ?Sized> Default for DictationMultiplexer<'a, Target> {
    fn default() -> Self {
        Self {
            generator: StreamIdGenerator::default(),
            stream_providers: BTreeMap::new(),
        }
    }
}

impl<'a, Target: ?Sized> DictationMultiplexer<'a, Target> {
    /// `GenerateStreamId`: a unique id for a new stream.
    pub fn generate_stream_id(&mut self) -> StreamId {
        self.generator.generate_next_id()
    }

    /// `UpdateTranscription`: forwards the transcription to the provider of
    /// `stream_id`. Returns false if no provider is registered for it.
    /// The text is bytes, as in the C++ `std::string`.
    pub fn update_transcription(
        &mut self,
        stream_id: StreamId,
        data: &[u8],
        is_final: bool,
    ) -> bool {
        match self.stream_providers.get_mut(&stream_id) {
            Some(provider) => {
                provider.on_transcription_updated(data, is_final);
                true
            }
            None => false,
        }
    }

    /// `SetStreamState`: forwards the state change to the provider of
    /// `stream_id`. Returns false if no provider is registered for it.
    pub fn set_stream_state(
        &mut self,
        stream_id: StreamId,
        state: StreamState,
        reason: StreamErrorReason,
    ) -> bool {
        match self.stream_providers.get_mut(&stream_id) {
            Some(provider) => {
                provider.on_stream_state_changed(state, reason);
                true
            }
            None => false,
        }
    }

    /// `RegisterStreamProvider`: associates `stream_provider` with `stream_id`,
    /// replacing any provider that was registered for it. A reference cannot be
    /// null, so the C++ `CHECK(stream_provider)` is the argument type.
    pub fn register_stream_provider(
        &mut self,
        stream_id: StreamId,
        stream_provider: &'a mut dyn StreamProvider<Target = Target>,
    ) {
        self.stream_providers.insert(stream_id, stream_provider);
    }

    /// `UnregisterStreamProvider`: removes the provider of `stream_id`, if any.
    pub fn unregister_stream_provider(&mut self, stream_id: StreamId) {
        self.stream_providers.remove(&stream_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s15::dictation_stream_provider::DictationStreamEndTrigger;

    /// A provider that records what it is sent.
    #[derive(Default)]
    struct FakeProvider {
        transcriptions: Vec<(Vec<u8>, bool)>,
        states: Vec<(StreamState, StreamErrorReason)>,
    }

    impl StreamProvider for FakeProvider {
        type Target = ();

        fn bind_to_target_and_connect(&mut self, _target: &mut ()) {}

        fn stop(&mut self, _trigger: DictationStreamEndTrigger) {}

        fn on_transcription_updated(&mut self, data: &[u8], is_final: bool) {
            self.transcriptions.push((data.to_vec(), is_final));
        }

        fn on_stream_state_changed(&mut self, state: StreamState, reason: StreamErrorReason) {
            self.states.push((state, reason));
        }

        fn get_state(&self) -> StreamState {
            StreamState::Initializing
        }

        fn get_target(&mut self) -> Option<&mut ()> {
            None
        }

        fn get_target_ref(&self) -> Option<&()> {
            None
        }
    }

    #[test]
    fn generated_ids_are_unique_and_start_at_one() {
        let mut multiplexer = DictationMultiplexer::<()>::default();
        assert_eq!(multiplexer.generate_stream_id().get_unsafe_value(), 1);
        assert_eq!(multiplexer.generate_stream_id().get_unsafe_value(), 2);
        assert_eq!(StreamId::default().get_unsafe_value(), 0);
    }

    #[test]
    fn messages_go_to_the_registered_provider_only() {
        let mut provider = FakeProvider::default();
        let mut other = FakeProvider::default();
        {
            let mut multiplexer = DictationMultiplexer::<()>::default();
            let first = multiplexer.generate_stream_id();
            let second = multiplexer.generate_stream_id();
            multiplexer.register_stream_provider(first, &mut provider);
            assert!(multiplexer.update_transcription(first, b"hello", false));
            assert!(multiplexer.set_stream_state(
                first,
                StreamState::Transcribing,
                StreamErrorReason::None,
            ));
            assert!(!multiplexer.update_transcription(second, b"lost", true));
            assert!(!multiplexer.set_stream_state(
                second,
                StreamState::Failed,
                StreamErrorReason::NoMicrophone,
            ));
            multiplexer.register_stream_provider(second, &mut other);
            multiplexer.unregister_stream_provider(first);
            assert!(!multiplexer.update_transcription(first, b"after", true));
        }
        assert_eq!(provider.transcriptions, vec![(b"hello".to_vec(), false)]);
        assert_eq!(
            provider.states,
            vec![(StreamState::Transcribing, StreamErrorReason::None)]
        );
        assert!(other.transcriptions.is_empty());
        assert!(other.states.is_empty());
    }

    #[test]
    fn transcription_bytes_that_are_not_utf8_are_kept() {
        let mut provider = FakeProvider::default();
        let mut multiplexer = DictationMultiplexer::<()>::default();
        let id = multiplexer.generate_stream_id();
        multiplexer.register_stream_provider(id, &mut provider);
        assert!(multiplexer.update_transcription(id, &[0xff, 0x00, 0x41], true));
        drop(multiplexer);
        assert_eq!(
            provider.transcriptions,
            vec![(vec![0xff, 0x00, 0x41], true)]
        );
    }
}
