// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/message_channel_strategy.h`.

use chromium_base::time::TimeDelta;
use remoting_base_s1::http_status::HttpStatus;
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;

/// Called when the channel is closed, with the reason (`base::OnceCallback`).
pub type ChannelClosedCallback = Box<dyn FnOnce(&HttpStatus)>;

/// An interface for handling use-case specific logic for MessageChannel.
pub trait MessageChannelStrategy {
    /// Called by the message channel to provide a callback which should be run
    /// each time a channel active message is received (`base::RepeatingClosure`).
    fn set_on_channel_active(&mut self, on_channel_active: Box<dyn FnMut()>);

    /// Creates the specific channel implementation for the stream.
    fn create_channel(
        &mut self,
        on_channel_ready: Box<dyn FnOnce()>,
        on_channel_closed: ChannelClosedCallback,
    ) -> Box<ScopedProtobufHttpRequest>;

    /// Returns the inactivity timeout for the stream.
    fn get_inactivity_timeout(&self) -> TimeDelta;
}
