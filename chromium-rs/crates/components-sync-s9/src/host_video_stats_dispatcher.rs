// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `remoting/protocol/host_video_stats_dispatcher.h` and `.cc`.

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

/// The `OnIncomingMessage` of `HostVideoStatsDispatcher`. The host does not
/// expect any message from the client, so the handler ignores them.
struct HostVideoStatsHandler;

impl IncomingMessageHandler for HostVideoStatsHandler {
    fn on_incoming_message(&self, _message: Box<CompoundBuffer>) {}
}

/// `HostVideoStatsDispatcher`: sends the frame statistics of the host to the
/// client. It is a `VideoStatsStub`, so the caller passes frame statistics to
/// it. It is held in an `Rc`, and [`get_weak_ptr`] gives the `WeakPtr` of the
/// C++ class.
pub struct HostVideoStatsDispatcher {
    base: ChannelDispatcherBase,
}

impl HostVideoStatsDispatcher {
    /// `HostVideoStatsDispatcher::HostVideoStatsDispatcher`.
    pub fn new(stream_name: &str) -> Rc<RefCell<Self>> {
        let channel_name = format!("{VIDEO_STATS_CHANNEL_NAME_PREFIX}{stream_name}");
        Rc::new(RefCell::new(Self {
            base: ChannelDispatcherBase::new(&channel_name, Rc::new(HostVideoStatsHandler)),
        }))
    }

    /// The channel of this dispatcher.
    pub fn base(&self) -> &ChannelDispatcherBase {
        &self.base
    }
}

/// `HostVideoStatsDispatcher::GetWeakPtr`.
pub fn get_weak_ptr(
    this: &Rc<RefCell<HostVideoStatsDispatcher>>,
) -> Weak<RefCell<HostVideoStatsDispatcher>> {
    Rc::downgrade(this)
}

impl VideoStatsStub for HostVideoStatsDispatcher {
    /// `HostVideoStatsDispatcher::OnVideoFrameStats`. The message is sent
    /// through the channel. It does nothing if the channel is not connected.
    fn on_video_frame_stats(&mut self, frame_id: u32, frame_stats: &HostFrameStats) {
        let mut message = FrameStatsMessage {
            frame_id: Some(frame_id),
            ..Default::default()
        };
        frame_stats.to_frame_stats_message(&mut message);
        self.base.send(&message, Box::new(|| {}));
    }
}
