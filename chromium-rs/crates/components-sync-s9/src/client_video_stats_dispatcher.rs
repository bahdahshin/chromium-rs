// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `remoting/protocol/client_video_stats_dispatcher.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::video_stats::FrameStatsMessage;
use remoting_base_s1::constants::VIDEO_STATS_CHANNEL_NAME_PREFIX;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_protocol_s2::frame_stats::HostFrameStats;
use remoting_protocol_s2::video_stats_stub::VideoStatsStub;
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, IncomingMessageHandler,
};
use remoting_protocol_s4::message_serialization::parse_message;

/// The `OnIncomingMessage` of `ClientVideoStatsDispatcher`. It is the handler
/// that the channel base calls, so it holds the stub.
struct ClientVideoStatsHandler {
    /// `video_stats_stub_`. The C++ raw pointer is kept by the caller, so the
    /// handler holds a `Weak`, and does nothing if the stub is gone.
    video_stats_stub: Weak<RefCell<dyn VideoStatsStub>>,
}

impl IncomingMessageHandler for ClientVideoStatsHandler {
    fn on_incoming_message(&self, message: Box<CompoundBuffer>) {
        let Some(stats_proto) = parse_message::<FrameStatsMessage>(&message) else {
            return;
        };
        // The C++ logs an error here, which is not ported.
        if !stats_proto.has_frame_id() {
            return;
        }
        let Some(stub) = self.video_stats_stub.upgrade() else {
            return;
        };
        stub.borrow_mut().on_video_frame_stats(
            stats_proto.frame_id(),
            &HostFrameStats::from_frame_stats_message(&stats_proto),
        );
    }
}

/// `ClientVideoStatsDispatcher`: receives the frame statistics that the host
/// sends, and passes them to a `VideoStatsStub`.
pub struct ClientVideoStatsDispatcher {
    base: ChannelDispatcherBase,
}

impl ClientVideoStatsDispatcher {
    /// `ClientVideoStatsDispatcher::ClientVideoStatsDispatcher`.
    pub fn new(stream_name: &str, video_stats_stub: Weak<RefCell<dyn VideoStatsStub>>) -> Self {
        let handler = Rc::new(ClientVideoStatsHandler { video_stats_stub });
        let channel_name = format!("{VIDEO_STATS_CHANNEL_NAME_PREFIX}{stream_name}");
        Self {
            base: ChannelDispatcherBase::new(&channel_name, handler),
        }
    }

    /// The channel of this dispatcher. The C++ class derives from
    /// `ChannelDispatcherBase`, so the base is reached through this method.
    pub fn base(&self) -> &ChannelDispatcherBase {
        &self.base
    }
}
