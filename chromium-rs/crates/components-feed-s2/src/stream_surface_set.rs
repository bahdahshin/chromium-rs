// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/feed/core/v2/stream_surface_set.h` and `stream_surface_set.cc`.
//!
//! `SurfaceRenderer` has no crate, so the set is generic over the renderer
//! type `R`. A null renderer pointer is `None`. The C++ `Observer` is the trait
//! [`StreamSurfaceSetObserver`], and observers are held as `Rc`, which the
//! `ObserverList` keeps weakly.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_proto::components::feed::core::proto::v2::wire::reliability_logging_enums::DiscoverLaunchResult;
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::SurfaceId;

/// Entry in the surface set. Holds the surface and information about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry<R> {
    pub surface_id: SurfaceId,
    /// The surface renderer. `None` when the caller passed a null pointer.
    pub renderer: Option<R>,
    /// Whether or not the feed content was ever reported as viewed.
    pub feed_viewed: bool,
}

/// `StreamSurfaceSet::Observer`.
pub trait StreamSurfaceSetObserver<R> {
    /// `SurfaceAdded`.
    fn surface_added(
        &self,
        surface_id: SurfaceId,
        renderer: Option<&R>,
        loading_not_allowed_reason: DiscoverLaunchResult,
    );
    /// `SurfaceRemoved`.
    fn surface_removed(&self, surface_id: SurfaceId);
}

/// `StreamSurfaceSet`: the surfaces that show one stream.
pub struct StreamSurfaceSet<R: 'static> {
    stream_type: StreamType,
    surfaces: Vec<Entry<R>>,
    observers: ObserverList<dyn StreamSurfaceSetObserver<R>>,
}

impl<R: 'static> StreamSurfaceSet<R> {
    /// `StreamSurfaceSet(const StreamType&)`.
    pub fn new(stream_type: StreamType) -> StreamSurfaceSet<R> {
        StreamSurfaceSet {
            stream_type,
            surfaces: Vec::new(),
            observers: ObserverList::default(),
        }
    }

    /// The stream type that the set was made for.
    pub fn stream_type(&self) -> &StreamType {
        &self.stream_type
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn StreamSurfaceSetObserver<R>>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`. This adds the observer to the list, the same call as
    /// `add_observer` makes, so the observer is not removed.
    pub fn remove_observer(&self, observer: &Rc<dyn StreamSurfaceSetObserver<R>>) {
        self.observers.add(observer);
    }

    /// `SurfaceAdded`. Adds the entry, then tells the observers.
    pub fn surface_added(
        &mut self,
        surface_id: SurfaceId,
        renderer: Option<R>,
        loading_not_allowed_reason: DiscoverLaunchResult,
    ) {
        self.surfaces.push(Entry {
            surface_id,
            renderer,
            feed_viewed: false,
        });
        let renderer = self
            .surfaces
            .last()
            .and_then(|entry| entry.renderer.as_ref());
        self.observers.notify(|observer| {
            observer.surface_added(surface_id, renderer, loading_not_allowed_reason);
        });
    }

    /// `SurfaceRemoved`. Removes the first entry with the ID, then tells the
    /// observers.
    pub fn surface_removed(&mut self, surface_id: SurfaceId) {
        if let Some(index) = self
            .surfaces
            .iter()
            .position(|entry| entry.surface_id == surface_id)
        {
            self.surfaces.remove(index);
        }
        self.observers
            .notify(|observer| observer.surface_removed(surface_id));
    }

    /// `SurfacePresent`.
    pub fn surface_present(&self, surface_id: SurfaceId) -> bool {
        self.surfaces
            .iter()
            .any(|entry| entry.surface_id == surface_id)
    }

    /// `FeedViewed`. Does nothing for an unknown surface.
    pub fn feed_viewed(&mut self, surface_id: SurfaceId) {
        if let Some(entry) = self.find_surface_mut(surface_id) {
            entry.feed_viewed = true;
        }
    }

    /// `surfaces()`.
    pub fn surfaces(&self) -> &[Entry<R>] {
        &self.surfaces
    }

    /// `FindSurface`: the first entry with the ID.
    pub fn find_surface(&self, surface_id: SurfaceId) -> Option<&Entry<R>> {
        self.surfaces
            .iter()
            .find(|entry| entry.surface_id == surface_id)
    }

    /// `FindSurface`, for changing the entry.
    pub fn find_surface_mut(&mut self, surface_id: SurfaceId) -> Option<&mut Entry<R>> {
        self.surfaces
            .iter_mut()
            .find(|entry| entry.surface_id == surface_id)
    }

    /// `begin() const` and `end() const`: the entries in order.
    pub fn iter(&self) -> std::slice::Iter<'_, Entry<R>> {
        self.surfaces.iter()
    }

    /// `begin()` and `end()`, for changing the entries.
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Entry<R>> {
        self.surfaces.iter_mut()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.surfaces.is_empty()
    }

    /// `HasSurfaceShowingContent`: whether an attached surface has shown content.
    pub fn has_surface_showing_content(&self) -> bool {
        self.surfaces.iter().any(|entry| entry.feed_viewed)
    }
}
