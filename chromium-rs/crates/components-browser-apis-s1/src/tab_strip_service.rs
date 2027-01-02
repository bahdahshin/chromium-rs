// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/tab_strip/tab_strip_service.h`.
//!
//! [`TabStripService`] is the interface that the tab strip API implements. The
//! C++ class is the implementation of the two generated direct-return stubs,
//! and its methods are pure virtual, so it is a trait.
//!
//! The generated mojom types that the interface names are in no crate. The
//! container and the error are associated types, and [`MojomTabStripService`]
//! and [`MojomTabStripExperimentService`] stand for the generated interfaces
//! that the receivers are for.

use std::rc::Rc;

use chromium_mojom::bindings::PendingReceiver;

/// `tabs_api::mojom::TabStripService`: the generated interface that
/// [`TabStripService::accept`] binds. No crate has its Rust form.
pub trait MojomTabStripService {}

/// `tabs_api::mojom::TabStripExperimentService`: the generated interface that
/// [`TabStripService::accept_experimental`] binds.
pub trait MojomTabStripExperimentService {}

/// `tabs_api::observation::TabStripApiBatchedObserver`. The header is not in
/// any crate, and the service only keeps the observers it is given.
pub trait TabStripApiBatchedObserver {}

/// `tabs_api::TabStripService`.
pub trait TabStripService {
    /// `mojom::ContainerPtr`: the tabs of the window, as the generated type.
    type Container;
    /// `mojo_base::mojom::ErrorPtr`.
    type Error;

    /// `GetTabsResult`: `base::expected<mojom::ContainerPtr,
    /// mojo_base::mojom::ErrorPtr>`.
    fn get_tabs_without_observation(&mut self) -> Result<Self::Container, Self::Error>;

    /// `AddObserver(observer)`. Users must register right after they retrieve
    /// the tabs.
    fn add_observer(&mut self, observer: Rc<dyn TabStripApiBatchedObserver>);

    /// `RemoveObserver(observer)`. Users must deregister before they shut down.
    fn remove_observer(&mut self, observer: &Rc<dyn TabStripApiBatchedObserver>);

    /// `Accept(client)`: binds the service to a client.
    fn accept(&mut self, client: PendingReceiver<dyn MojomTabStripService>);

    /// `AcceptExperimental(client)`: binds the experimental service to a
    /// client. Not compiled on Android, and this port covers Linux.
    fn accept_experimental(&mut self, client: PendingReceiver<dyn MojomTabStripExperimentService>);
}
