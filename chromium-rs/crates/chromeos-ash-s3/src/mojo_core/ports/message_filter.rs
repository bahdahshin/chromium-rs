// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/ports/message_filter.h`.

/// `mojo_legacy::core::ports::MessageFilter`: decides which user message
/// events are accepted. The C++ `UserMessageEvent` is in another file, so the
/// event type is an associated type.
pub trait MessageFilter {
    /// The message event type that the filter is applied to.
    type Message;

    /// `Match(message)`: true if `message` should be accepted by whoever
    /// applies this filter.
    fn matches(&self, message: &Self::Message) -> bool;
}
