// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/features/feature_channel.{h,cc}`.
//!
//! The C++ keeps the channel in globals. Here each thread has its own copy,
//! because tests run on several threads.

use components_variations_s2::channel::Channel;
use std::cell::Cell;

#[derive(Clone, Copy)]
struct ChannelState {
    current_channel: Channel,
    overridden_channel: Channel,
    override_count: i32,
}

thread_local! {
    static STATE: Cell<ChannelState> = const {
        Cell::new(ChannelState {
            current_channel: Channel::Stable,
            overridden_channel: Channel::Stable,
            override_count: 0,
        })
    };
}

/// `GetCurrentChannel()`: the overridden channel while a
/// [`ScopedCurrentChannel`] is alive, else the current channel.
pub fn get_current_channel() -> Channel {
    let state = STATE.with(Cell::get);
    if state.override_count != 0 {
        state.overridden_channel
    } else {
        state.current_channel
    }
}

/// `SetCurrentChannel(channel)`.
pub fn set_current_channel(channel: Channel) {
    STATE.with(|state| {
        let mut value = state.get();
        // Write only a new value, as the C++ does.
        if channel != value.current_channel {
            value.current_channel = channel;
            state.set(value);
        }
    });
}

/// `ScopedCurrentChannel`: overrides the channel until it is dropped.
#[derive(Debug)]
pub struct ScopedCurrentChannel {
    channel: Channel,
    original_overridden_channel: Channel,
    original_override_count: i32,
}

impl ScopedCurrentChannel {
    /// `ScopedCurrentChannel(channel)`.
    pub fn new(channel: Channel) -> Self {
        STATE.with(|state| {
            let mut value = state.get();
            let scoped = Self {
                channel,
                original_overridden_channel: value.overridden_channel,
                original_override_count: value.override_count,
            };
            value.overridden_channel = channel;
            value.override_count += 1;
            state.set(value);
            scoped
        })
    }

    /// `channel()`: the channel that this scope sets.
    pub fn channel(&self) -> Channel {
        self.channel
    }
}

impl Drop for ScopedCurrentChannel {
    /// `~ScopedCurrentChannel()`.
    ///
    /// # Panics
    ///
    /// Panics if the scopes are not nested, as the C++ `DCHECK_EQ`s say.
    fn drop(&mut self) {
        STATE.with(|state| {
            let mut value = state.get();
            debug_assert_eq!(
                self.original_override_count + 1,
                value.override_count,
                "Scoped channel setters are not nested properly"
            );
            debug_assert_eq!(
                value.overridden_channel, self.channel,
                "Scoped channel setters are not nested properly"
            );
            value.overridden_channel = self.original_overridden_channel;
            value.override_count -= 1;
            state.set(value);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_channel_is_stable() {
        assert_eq!(Channel::Stable, get_current_channel());
    }

    #[test]
    fn set_current_channel_changes_the_channel() {
        set_current_channel(Channel::Dev);
        assert_eq!(Channel::Dev, get_current_channel());
        set_current_channel(Channel::Stable);
        assert_eq!(Channel::Stable, get_current_channel());
    }

    #[test]
    fn scoped_channel_overrides_and_restores() {
        {
            let scoped = ScopedCurrentChannel::new(Channel::Canary);
            assert_eq!(Channel::Canary, scoped.channel());
            assert_eq!(Channel::Canary, get_current_channel());
        }
        assert_eq!(Channel::Stable, get_current_channel());
    }

    #[test]
    fn scoped_channels_nest() {
        let outer = ScopedCurrentChannel::new(Channel::Beta);
        assert_eq!(Channel::Beta, get_current_channel());
        {
            let _inner = ScopedCurrentChannel::new(Channel::Unknown);
            assert_eq!(Channel::Unknown, get_current_channel());
        }
        assert_eq!(Channel::Beta, get_current_channel());
        drop(outer);
        assert_eq!(Channel::Stable, get_current_channel());
    }

    #[test]
    fn set_current_channel_is_hidden_by_a_scope() {
        set_current_channel(Channel::Dev);
        {
            let _scoped = ScopedCurrentChannel::new(Channel::Beta);
            assert_eq!(Channel::Beta, get_current_channel());
        }
        assert_eq!(Channel::Dev, get_current_channel());
        set_current_channel(Channel::Stable);
    }
}
