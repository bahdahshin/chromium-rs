// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/capture_stream_manager.h`.
//!
//! The C++ `CaptureStream` class is not in any crate, so it is the associated
//! type `CaptureStream`. The C++ `WeakPtr<CaptureStream>` is `Weak`.
//!
//! The C++ `const` overloads of `GetStream()` and `GetActiveStreams()` only call
//! the non-const versions, which here take `&self` and cover both cases. Their
//! results are `Weak`, which is the same for `WeakPtr<const CaptureStream>`.

use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use remoting_host_s1::base::screen_resolution::ScreenResolution;
use remoting_host_s1::webrtc_types::ScreenId;

/// `CaptureStreamManager::AddStreamResult`: the stream, or an error message.
pub type AddStreamResult<S> = Result<Weak<S>, String>;

/// `CaptureStreamManager::AddStreamCallback`.
pub type AddStreamCallback<S> = Box<dyn FnOnce(AddStreamResult<S>)>;

/// A subscription that removes its observer when it is dropped. This is
/// `base::ScopedClosureRunner`.
#[must_use]
pub struct Subscription(Option<Box<dyn FnOnce()>>);

impl Subscription {
    /// Creates a subscription that runs `on_drop` when it is dropped.
    pub fn new(on_drop: Box<dyn FnOnce()>) -> Self {
        Self(Some(on_drop))
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(on_drop) = self.0.take() {
            on_drop();
        }
    }
}

/// `CaptureStreamManager::Observer`: observes stream additions and removals.
/// Its methods do nothing by default.
pub trait Observer<S: ?Sized> {
    /// Called when a monitor stream is added.
    fn on_pipewire_capture_stream_added(&self, _stream: Weak<S>) {}

    /// Called when a monitor stream is removed.
    fn on_pipewire_capture_stream_removed(&self, _screen_id: ScreenId) {}
}

/// An interface for a class that adds and removes a PipeWire stream, and
/// associates it with a screen ID.
///
/// It manages two kinds of streams. A "virtual stream" is one for which this
/// interface creates and deletes the virtual monitor. A "monitor stream" is one
/// whose monitor is physical, or virtual but managed by something else. Callers
/// create a virtual stream and its monitor with `add_virtual_stream()`, and
/// delete both with `remove_virtual_stream()`. When a monitor that this
/// interface does not manage is found, a monitor stream is created for it, and
/// observers are told. Callers cannot remove a monitor stream with this
/// interface.
pub trait CaptureStreamManager {
    /// The `CaptureStream` class.
    type CaptureStream: ?Sized;

    /// Adds an observer. Dropping the returned subscription removes it.
    fn add_observer(&mut self, observer: Rc<dyn Observer<Self::CaptureStream>>) -> Subscription;

    /// Returns the stream for `screen_id`. A stream is returned only after the
    /// callback that was passed to `add_virtual_stream()` has run.
    fn get_stream(&self, screen_id: ScreenId) -> Weak<Self::CaptureStream>;

    /// Adds a virtual stream and creates the virtual monitor with the initial
    /// resolution. `callback` runs when the stream is added, or fails to be.
    fn add_virtual_stream(
        &mut self,
        initial_resolution: &ScreenResolution,
        callback: AddStreamCallback<Self::CaptureStream>,
    );

    /// Removes a virtual stream and destroys its virtual monitor. It cannot
    /// remove a monitor stream.
    fn remove_virtual_stream(&mut self, screen_id: ScreenId);

    /// Returns all active streams, in order of screen ID.
    fn get_active_streams(&self) -> BTreeMap<ScreenId, Weak<Self::CaptureStream>>;
}
