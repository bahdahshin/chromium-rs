// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/audio_stream_broker.h` and `.cc`.
//!
//! The brokers are used on the IO thread. A loopback sink and source refer to
//! each other, so the sink is held weakly by the source.

use std::rc::Weak;

use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::media::mojo::mojom::audio_output_stream::AudioOutputStreamProviderClient;
use chromium_mojom::media::mojo::mojom::audio_processing::AudioProcessingConfig;
use chromium_mojom::media::mojo::mojom::audio_stream_factory::AudioStreamFactory;
use content_public_s1::child_process_id::ChildProcessId;
use content_public_s1::global_routing_id::GlobalRenderFrameHostToken;
use media_base_s1::audio_parameters::AudioParameters;

use crate::stand_ins::RendererAudioInputStreamFactoryClient;

/// `AudioStreamBroker::LoopbackSink`: receives the audio of a loopback source.
pub trait LoopbackSink {
    /// `LoopbackSink::OnSourceGone`: the source has gone away.
    fn on_source_gone(&self);
}

/// `AudioStreamBroker::LoopbackSource`: a source of loopback audio.
pub trait LoopbackSource {
    /// `LoopbackSource::AddLoopbackSink`.
    fn add_loopback_sink(&mut self, sink: Weak<dyn LoopbackSink>);

    /// `LoopbackSource::RemoveLoopbackSink`. Does nothing if the sink is not
    /// in the list.
    fn remove_loopback_sink(&mut self, sink: &Weak<dyn LoopbackSink>);

    /// `LoopbackSource::GetGroupID`.
    fn get_group_id(&self) -> &UnguessableToken;
}

/// Called with the broker when it is deleted. `AudioStreamBroker::DeleterCallback`.
pub type DeleterCallback = Box<dyn FnOnce(&dyn AudioStreamBroker)>;

/// The data that every `AudioStreamBroker` has: the process and frame it is
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioStreamBrokerState {
    render_process_id: ChildProcessId,
    /// Mutable so that shared audio output stream brokers can be reparented to
    /// a surviving frame in the same process when their frame is deleted.
    render_frame_id: i32,
}

impl AudioStreamBrokerState {
    /// `AudioStreamBroker::AudioStreamBroker(render_process_id, render_frame_id)`.
    pub fn new(render_process_id: ChildProcessId, render_frame_id: i32) -> Self {
        AudioStreamBrokerState {
            render_process_id,
            render_frame_id,
        }
    }
}

/// `content::AudioStreamBroker`: brokers a connection between a client (in
/// general a renderer) and the audio service, and sets up the objects used to
/// monitor the stream.
pub trait AudioStreamBroker {
    /// The state of the broker.
    fn state(&self) -> &AudioStreamBrokerState;

    /// `AudioStreamBroker::CreateStream`: creates the stream through `factory`.
    fn create_stream(&mut self, factory: &dyn AudioStreamFactory);

    /// `AudioStreamBroker::render_process_id`.
    fn render_process_id(&self) -> ChildProcessId {
        self.state().render_process_id
    }

    /// `AudioStreamBroker::render_frame_id`.
    fn render_frame_id(&self) -> i32 {
        self.state().render_frame_id
    }
}

/// `content::AudioStreamBrokerFactory`: used for dependency injection into
/// `ForwardingAudioStreamFactory`. Used on the IO thread.
pub trait AudioStreamBrokerFactory {
    /// `AudioStreamBrokerFactory::CreateAudioInputStreamBroker`.
    #[allow(clippy::too_many_arguments)]
    fn create_audio_input_stream_broker(
        &self,
        render_process_id: ChildProcessId,
        render_frame_id: i32,
        device_id: &str,
        params: &AudioParameters,
        group_id: &UnguessableToken,
        shared_memory_count: u32,
        enable_agc: bool,
        processing_config: Option<AudioProcessingConfig>,
        deleter: DeleterCallback,
        renderer_factory_client: PendingRemote<dyn RendererAudioInputStreamFactoryClient>,
    ) -> Box<dyn AudioStreamBroker>;

    /// `AudioStreamBrokerFactory::CreateAudioLoopbackStreamBroker`.
    #[allow(clippy::too_many_arguments)]
    fn create_audio_loopback_stream_broker(
        &self,
        render_process_id: ChildProcessId,
        render_frame_id: i32,
        source: &mut dyn LoopbackSource,
        params: &AudioParameters,
        shared_memory_count: u32,
        mute_source: bool,
        deleter: DeleterCallback,
        renderer_factory_client: PendingRemote<dyn RendererAudioInputStreamFactoryClient>,
    ) -> Box<dyn AudioStreamBroker>;

    /// `AudioStreamBrokerFactory::CreateAudioOutputStreamBroker`.
    #[allow(clippy::too_many_arguments)]
    fn create_audio_output_stream_broker(
        &self,
        render_process_id: ChildProcessId,
        render_frame_id: i32,
        main_frame_token: &GlobalRenderFrameHostToken,
        stream_id: i32,
        output_device_id: &str,
        params: &AudioParameters,
        group_id: &UnguessableToken,
        deleter: DeleterCallback,
        client: PendingRemote<dyn AudioOutputStreamProviderClient>,
    ) -> Box<dyn AudioStreamBroker>;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Broker {
        state: AudioStreamBrokerState,
        created: bool,
    }

    impl AudioStreamBroker for Broker {
        fn state(&self) -> &AudioStreamBrokerState {
            &self.state
        }

        fn create_stream(&mut self, _factory: &dyn AudioStreamFactory) {
            self.created = true;
        }
    }

    #[test]
    fn broker_reports_its_process_and_frame() {
        let broker = Broker {
            state: AudioStreamBrokerState::new(ChildProcessId::from_unsafe_value(3), 9),
            created: false,
        };
        assert_eq!(
            broker.render_process_id(),
            ChildProcessId::from_unsafe_value(3)
        );
        assert_eq!(broker.render_frame_id(), 9);
        assert!(!broker.created);
    }
}
