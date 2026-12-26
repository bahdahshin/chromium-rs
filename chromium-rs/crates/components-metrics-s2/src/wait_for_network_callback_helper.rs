// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/wait_for_network_callback_helper.{h,cc}`.

/// `WaitForNetworkCallbackHelper`: delays callbacks while the network is
/// offline, and runs them when it comes back online.
pub trait WaitForNetworkCallbackHelper {
    /// Whether the network is offline, so that calls are delayed.
    fn are_network_calls_delayed(&self) -> bool;

    /// Runs `callback` when there is a network connection. Runs it at once if
    /// the calls are not delayed.
    fn delay_network_call(&self, callback: Box<dyn FnOnce()>);

    /// Turns the delay off when `disable` is true, so that
    /// [`Self::are_network_calls_delayed`] is false and
    /// [`Self::delay_network_call`] runs its callback at once. Implementations
    /// that want this for tests override it. The default panics, as the C++
    /// `NOTREACHED()` does.
    ///
    /// # Panics
    ///
    /// The default always panics.
    fn disable_network_calls_delayed_for_testing(&self, _disable: bool) {
        panic!("DisableNetworkCallsDelayedForTesting must be overridden by a subclass used for testing");
    }
}
